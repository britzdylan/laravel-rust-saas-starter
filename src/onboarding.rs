use std::collections::HashSet;

use laravel::config::database::Database;
use laravel::mail;
use laravel::prelude::*;
use laravel::time::{Span, Timestamp};

use crate::http::handlers::{dashboard, profiles, team_settings};
use crate::mail::{CompleteProfile, GettingStarted, InviteYourTeam, OnboardingCheckIn, email_url};
use crate::models::{LifecycleEmail, Scope, User};
use crate::notifications::{NotificationKind, queue_if_allowed};

pub const ONBOARDING_PERIOD: &str = "onboarding";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepCondition {
    Always,
    MissingAvatar,
    SingleMemberTeam,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepEmail {
    GettingStarted,
    CompleteProfile,
    InviteYourTeam,
    CheckIn,
}

#[derive(Clone, Debug)]
pub struct OnboardingStep {
    pub key: &'static str,
    pub delay: Span,
    pub condition: StepCondition,
    pub email: StepEmail,
}

pub fn steps() -> Vec<OnboardingStep> {
    vec![
        OnboardingStep {
            key: "getting_started",
            delay: 1.hours(),
            condition: StepCondition::Always,
            email: StepEmail::GettingStarted,
        },
        OnboardingStep {
            key: "complete_profile",
            delay: 1.day(),
            condition: StepCondition::MissingAvatar,
            email: StepEmail::CompleteProfile,
        },
        OnboardingStep {
            key: "invite_team",
            delay: 3.days(),
            condition: StepCondition::SingleMemberTeam,
            email: StepEmail::InviteYourTeam,
        },
        OnboardingStep {
            key: "check_in",
            delay: 7.days(),
            condition: StepCondition::Always,
            email: StepEmail::CheckIn,
        },
    ]
}

pub async fn send_due_emails() -> laravel::Result<()> {
    let now = database_now();
    let cutoff = now.minus(1.hours());
    let users = User::query()
        .filter(User::email_verified_at.is_not_null())
        .filter(User::email_verified_at.le(cutoff))
        .order_by(User::id)
        .get()
        .await?;

    for user in users {
        let result = queue_if_allowed(&user, NotificationKind::Onboarding, async || {
            send_due_step(&user, now).await
        })
        .await;

        if let Err(error) = result {
            let error = safe_error(&error, &user);
            tracing::error!(user_id = user.id, error = %error, "Onboarding email failed");
        }
    }

    Ok(())
}

fn database_now() -> Timestamp {
    let config = laravel::config();
    let database = config.section::<Database>();
    let precision = database
        .connections
        .get(&database.default)
        .map_or(6, |connection| connection.time_precision);
    let step = 10_i128.pow(u32::from(9_u8.saturating_sub(precision.min(9))));
    let nanos = laravel::now().timestamp().as_nanosecond();

    Timestamp::from_nanosecond(nanos - nanos.rem_euclid(step)).expect("truncating a timestamp stays in range")
}

async fn send_due_step(user: &User, now: Timestamp) -> laravel::Result<()> {
    let Some(verified_at) = user.email_verified_at else {
        return Ok(());
    };

    let claimed = LifecycleEmail::query()
        .filter(LifecycleEmail::scope_type.eq(Scope::User(user.id).scope_type()))
        .filter(LifecycleEmail::scope_id.eq(user.id))
        .filter(LifecycleEmail::period.eq(ONBOARDING_PERIOD))
        .get()
        .await?;
    let claimed_kinds: HashSet<String> = claimed.into_iter().map(|row| row.kind).collect();

    for step in steps() {
        if claimed_kinds.contains(step.key) {
            continue;
        }

        let due = verified_at.plus(step.delay);
        if due > now {
            continue;
        }
        if due.diff_in_seconds(&now) > 48 * 3_600 {
            continue;
        }
        if !condition_met(user, step.condition).await? {
            continue;
        }

        let won = LifecycleEmail::claim(Scope::User(user.id), step.key, ONBOARDING_PERIOD).await?;
        if !won {
            return Ok(());
        }

        queue_step(user, step.email).await?;

        return Ok(());
    }

    Ok(())
}

async fn condition_met(user: &User, condition: StepCondition) -> laravel::Result<bool> {
    match condition {
        StepCondition::Always => Ok(true),
        StepCondition::MissingAvatar => Ok(user.avatar_path.is_none()),
        StepCondition::SingleMemberTeam => match user.current_team().await? {
            Some((team, _)) => Ok(team.users().query().count().await? == 1),
            None => Ok(false),
        },
    }
}

async fn queue_step(user: &User, email: StepEmail) -> laravel::Result<()> {
    match email {
        StepEmail::GettingStarted => {
            let dashboard_url = email_url(&route!(dashboard::show)?)?;

            mail::to(user)
                .queue(GettingStarted {
                    first_name: user.first_name.clone(),
                    dashboard_url,
                })
                .await
        }
        StepEmail::CompleteProfile => {
            let profile_url = email_url(&route!(profiles::edit)?)?;

            mail::to(user)
                .queue(CompleteProfile {
                    first_name: user.first_name.clone(),
                    profile_url,
                })
                .await
        }
        StepEmail::InviteYourTeam => {
            let (team, _) = user
                .current_team()
                .await?
                .ok_or_else(|| laravel::Error::msg("the user has no current team"))?;
            let settings_url = email_url(&route!(team_settings::edit, &team)?)?;

            mail::to(user)
                .queue(InviteYourTeam {
                    first_name: user.first_name.clone(),
                    team_name: team.name.clone(),
                    settings_url,
                })
                .await
        }
        StepEmail::CheckIn => {
            let dashboard_url = email_url(&route!(dashboard::show)?)?;

            mail::to(user)
                .queue(OnboardingCheckIn {
                    first_name: user.first_name.clone(),
                    dashboard_url,
                })
                .await
        }
    }
}

fn safe_error(error: &laravel::Error, user: &User) -> String {
    let mut message = error.to_string();

    if !user.email.is_empty() {
        message = message.replace(&user.email, "[redacted]");
    }

    message = message
        .split_whitespace()
        .map(|word| {
            if word == "Bearer" {
                "[redacted]".to_owned()
            } else if word.starts_with("http://") || word.starts_with("https://") {
                word.split_once('?')
                    .map_or_else(|| word.to_owned(), |(base, _)| base.to_owned())
            } else if word.contains("signature=") || word.contains("token=") {
                "[redacted]".to_owned()
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    message
}
