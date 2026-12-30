use laravel::auth::events::Registered;
use laravel::auth::{Auth, EmailVerification, MustVerifyEmail, Passwords};
use laravel::db;
use laravel::mail;
use laravel::model::{create, joined, update};
use laravel::prelude::*;

use crate::http::handlers::password_resets;
use crate::http::handlers::registrations::Registration;
use crate::http::limits;
use crate::mail::{ResetYourPassword, VerifyYourEmail, email_signed_url, email_url};
use crate::models::{Team, TeamMembership, TeamRole, User};
use crate::notifications::{NotificationKind, queue_if_allowed};

pub async fn register(
    auth: &Auth<User>,
    verification: &EmailVerification<User>,
    form: &Registration,
    locale: Option<String>,
) -> laravel::Result<User> {
    // Before the account exists, so that a refused request leaves nothing behind.
    limits::email_to(&form.email).await?;

    let user = db::transaction(async |_| {
        let user = create!(User {
            first_name: &form.first_name,
            last_name: &form.last_name,
            email: &form.email,
            password: &form.password,
            locale: locale,
        })
        .await?;

        let team = create!(Team {
            name: user.full_name(),
            personal: true,
        })
        .await?;

        team.users()
            .attach((&user, joined!(TeamMembership { role: TeamRole::Owner })))
            .await?;

        queue_verification_link(verification, &user).await?;

        let mut user = user;
        update!(user {
            current_team_id: Some(team.id)
        })
        .await?;

        laravel::event::dispatch(Registered { user: user.clone() }).await?;

        Ok(user)
    })
    .await?;

    auth.login(&user).await?;

    Ok(user)
}

// The application sends its own emails, with its own layout, instead of the framework's.

pub async fn send_verification_link(verification: &EmailVerification<User>, user: &User) -> laravel::Result<()> {
    if user.has_verified_email() {
        return Ok(());
    }

    limits::email_to(&user.email).await?;

    queue_verification_link(verification, user).await
}

async fn queue_verification_link(verification: &EmailVerification<User>, user: &User) -> laravel::Result<()> {
    let url = email_signed_url(&verification.url(user)?)?;

    queue_if_allowed(user, NotificationKind::Always, async || {
        mail::to(user).queue(VerifyYourEmail::new(url)).await
    })
    .await
}

pub async fn send_reset_link(passwords: &Passwords<User>, email: &str) -> laravel::Result<()> {
    // Before the account is looked up, so that a known and an unknown address get the same answer.
    limits::email_to(email).await?;

    passwords
        .send_reset_link_with(email, async |user, token| {
            let url = email_url(&route!(password_resets::create, token = &token, email = email)?)?;

            queue_if_allowed(&user, NotificationKind::Always, async || {
                mail::to(&user).queue(ResetYourPassword::new(url, token)).await
            })
            .await
        })
        .await
}
