use std::fs;
use std::path::PathBuf;

use app::mail::{CompleteProfile, GettingStarted, InviteYourTeam, OnboardingCheckIn};
use app::models::{LifecycleEmail, NotificationPreferences, Team, User};
use laravel::db;
use laravel::mail::{self, MailFake};
use laravel::testing::prelude::*;
use serde_json::Value;

const ORIGIN: &str = "https://app.example.test:8443";

fn app_url_app() -> Application {
    app::testing::configure().with_envs([("APP_URL", ORIGIN)]).create()
}

fn log_directory() -> PathBuf {
    std::env::temp_dir().join(format!("app-onboarding-email-logs-{}", std::process::id()))
}

fn logging_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("LOG_CHANNEL", "daily"),
            ("LOG_FORMAT", "json"),
            ("LOG_LEVEL", "info"),
            ("OTEL_SDK_DISABLED", "true"),
        ])
        .with_config(|config, _| config.logging.path = log_directory())
        .create()
}

fn read_log_lines() -> Vec<Value> {
    let Ok(entries) = fs::read_dir(log_directory()) else {
        return Vec::new();
    };

    let mut lines = Vec::new();
    for entry in entries.flatten() {
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        for line in contents.lines() {
            if let Ok(value) = serde_json::from_str::<Value>(line) {
                lines.push(value);
            }
        }
    }
    lines
}

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").email("ada@example.com"))
        .create()
        .await
}

async fn current_team_of(user: &User) -> laravel::Result<Team> {
    let user = User::find_or_fail(user.id).await?;
    let (team, _) = user
        .current_team()
        .await?
        .ok_or_else(|| laravel::Error::msg("the user has no current team"))?;

    Ok(team)
}

async fn onboarding_rows(user: &User) -> laravel::Result<Vec<LifecycleEmail>> {
    LifecycleEmail::query()
        .filter(LifecycleEmail::scope_type.eq("user"))
        .filter(LifecycleEmail::scope_id.eq(user.id))
        .filter(LifecycleEmail::period.eq("onboarding"))
        .order_by(LifecycleEmail::id)
        .get()
        .await
}

async fn onboarding_kinds(user: &User) -> laravel::Result<Vec<String>> {
    Ok(onboarding_rows(user).await?.into_iter().map(|row| row.kind).collect())
}

fn queued_to<M: laravel::mail::Mailable>(mail: &MailFake, address: &str) -> usize {
    mail.queued::<M>().iter().filter(|sent| sent.has_to(address)).count()
}

fn assert_no_onboarding_email_to(mail: &MailFake, address: &str) {
    for (name, count) in [
        ("GettingStarted", queued_to::<GettingStarted>(mail, address)),
        ("CompleteProfile", queued_to::<CompleteProfile>(mail, address)),
        ("InviteYourTeam", queued_to::<InviteYourTeam>(mail, address)),
        ("OnboardingCheckIn", queued_to::<OnboardingCheckIn>(mail, address)),
    ] {
        assert_eq!(count, 0, "{name} was queued to {address}");
    }
}

fn assert_queued_email<M: laravel::mail::Mailable>(
    mail: &MailFake,
    address: &str,
    subject: &str,
    heading: &str,
    body: &str,
    button: &str,
    url: &str,
) {
    let queued = mail.queued::<M>();
    let matching: Vec<_> = queued.iter().filter(|sent| sent.has_to(address)).collect();
    assert_eq!(
        matching.len(),
        1,
        "expected one `{subject}` email to {address}, got {} of this type",
        queued.len()
    );
    let sent = matching[0];

    assert_eq!(sent.subject(), subject, "subject mismatch");

    let html = sent.html().unwrap_or_else(|| panic!("{subject}: missing HTML part"));
    assert!(html.contains(heading), "{subject}: HTML missing heading `{heading}`");
    assert!(html.contains(body), "{subject}: HTML missing body `{body}`");
    assert!(html.contains(button), "{subject}: HTML missing button `{button}`");
    let escaped = url.replace('&', "&amp;");
    assert!(
        html.contains(&escaped),
        "{subject}: HTML missing action URL `{escaped}`"
    );

    let text = sent.text().unwrap_or_else(|| panic!("{subject}: missing text part"));
    assert!(text.contains(heading), "{subject}: text missing heading `{heading}`");
    assert!(text.contains(body), "{subject}: text missing body `{body}`");
    assert!(text.contains(button), "{subject}: text missing button `{button}`");
    assert!(text.contains(url), "{subject}: text missing action URL `{url}`");
}

#[laravel::test]
async fn no_step_is_sent_before_its_delay(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;

    app.travel(59.minutes());
    app::console::send_onboarding_emails().await?;

    assert_no_onboarding_email_to(&mail, &ada.email);
    assert!(onboarding_rows(&ada).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn each_step_sends_at_its_delay_and_only_once(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let app_name = laravel::config().app.name.clone();
    let origin = laravel::config().app.url.trim_end_matches('/').to_owned();
    let team = current_team_of(&ada).await?;

    // US1.2: getting started at 1 hour after verification.
    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;

    assert_queued_email::<GettingStarted>(
        &mail,
        &ada.email,
        "Getting started",
        "Getting started",
        &format!("Hi Ada, your {app_name} account is ready. Open your dashboard to see your team and get started."),
        "Open your dashboard",
        &format!("{origin}/dashboard"),
    );
    let rows = onboarding_rows(&ada).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].scope_type, "user");
    assert_eq!(rows[0].scope_id, ada.id);
    assert_eq!(rows[0].kind, "getting_started");
    assert_eq!(rows[0].period, "onboarding");
    let getting_started_claimed_at = rows[0].claimed_at;

    // US1.6: a second run at the same clock sends nothing and keeps the row.
    app::console::send_onboarding_emails().await?;
    assert_eq!(queued_to::<GettingStarted>(&mail, &ada.email), 1);
    assert_eq!(queued_to::<CompleteProfile>(&mail, &ada.email), 0);
    assert_eq!(queued_to::<InviteYourTeam>(&mail, &ada.email), 0);
    assert_eq!(queued_to::<OnboardingCheckIn>(&mail, &ada.email), 0);
    let rows = onboarding_rows(&ada).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].claimed_at, getting_started_claimed_at);

    // US1.3: complete your profile at 1 day after verification.
    app.travel(23.hours());
    app::console::send_onboarding_emails().await?;

    assert_queued_email::<CompleteProfile>(
        &mail,
        &ada.email,
        "Complete your profile",
        "Complete your profile",
        "Hi Ada, add a profile picture so your team knows who you are.",
        "Update your profile",
        &format!("{origin}/settings/profile"),
    );
    assert_eq!(queued_to::<GettingStarted>(&mail, &ada.email), 1);
    assert_eq!(queued_to::<InviteYourTeam>(&mail, &ada.email), 0);
    assert_eq!(queued_to::<OnboardingCheckIn>(&mail, &ada.email), 0);
    let rows = onboarding_rows(&ada).await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].kind, "getting_started");
    assert_eq!(rows[1].kind, "complete_profile");
    let complete_profile_claimed_at = rows[1].claimed_at;

    // US1.6: a second run at the same clock sends no duplicate.
    app::console::send_onboarding_emails().await?;
    assert_eq!(queued_to::<CompleteProfile>(&mail, &ada.email), 1);
    let rows = onboarding_rows(&ada).await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].claimed_at, complete_profile_claimed_at);

    // US1.4: invite your team at 3 days after verification.
    app.travel(2.days());
    app::console::send_onboarding_emails().await?;

    assert_queued_email::<InviteYourTeam>(
        &mail,
        &ada.email,
        "Invite your team",
        "Invite your team",
        &format!(
            "Hi Ada, you can invite people to {} by email from your team settings.",
            team.name
        ),
        "Open team settings",
        &format!("{origin}/teams/{}/settings", team.id),
    );
    assert_eq!(queued_to::<CompleteProfile>(&mail, &ada.email), 1);
    assert_eq!(queued_to::<OnboardingCheckIn>(&mail, &ada.email), 0);
    let rows = onboarding_rows(&ada).await?;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2].kind, "invite_team");

    // US1.5: onboarding check in at 7 days after verification.
    app.travel(4.days());
    app::console::send_onboarding_emails().await?;

    assert_queued_email::<OnboardingCheckIn>(
        &mail,
        &ada.email,
        "Your first week",
        "Your first week",
        &format!("Hi Ada, you have had your {app_name} account for a week. Open your dashboard to see what is new."),
        "Go to your dashboard",
        &format!("{origin}/dashboard"),
    );
    let rows = onboarding_rows(&ada).await?;
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[3].kind, "check_in");
    assert_eq!(queued_to::<GettingStarted>(&mail, &ada.email), 1);
    assert_eq!(queued_to::<CompleteProfile>(&mail, &ada.email), 1);
    assert_eq!(queued_to::<InviteYourTeam>(&mail, &ada.email), 1);
    assert_eq!(queued_to::<OnboardingCheckIn>(&mail, &ada.email), 1);

    Ok(())
}

#[laravel::test]
async fn unverified_users_are_skipped(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = User::factory()
        .unverified()
        .state(|user, _| user.email("ada@example.com"))
        .create()
        .await?;

    app.travel(10.days());
    app::console::send_onboarding_emails().await?;

    assert_no_onboarding_email_to(&mail, &ada.email);
    assert!(onboarding_rows(&ada).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn complete_profile_requires_no_avatar(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;

    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;
    assert_eq!(queued_to::<GettingStarted>(&mail, &ada.email), 1);

    let user_id = i64::try_from(ada.id).unwrap();
    let path = "avatars/ada.png";
    db::query!("UPDATE users SET avatar_path = {path} WHERE id = {user_id}")
        .statement()
        .await?;

    app.travel(23.hours());
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<CompleteProfile>(&mail, &ada.email), 0);
    assert_eq!(onboarding_kinds(&ada).await?, vec!["getting_started"]);

    app.travel(2.days());
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<InviteYourTeam>(&mail, &ada.email), 1);
    assert_eq!(onboarding_kinds(&ada).await?, vec!["getting_started", "invite_team"]);

    Ok(())
}

#[laravel::test]
async fn invite_team_requires_a_single_member_team(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let grace = User::factory()
        .state(|user, _| user.email("grace@example.com"))
        .create()
        .await?;

    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;
    app.travel(23.hours());
    app::console::send_onboarding_emails().await?;
    assert_eq!(
        onboarding_kinds(&ada).await?,
        vec!["getting_started", "complete_profile"]
    );

    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let user_id = i64::try_from(ada.id).unwrap();
    let team_id = i64::try_from(acme.id).unwrap();
    db::query!("UPDATE users SET current_team_id = {team_id} WHERE id = {user_id}")
        .statement()
        .await?;

    app.travel(2.days());
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<InviteYourTeam>(&mail, &ada.email), 0);
    assert_eq!(
        onboarding_kinds(&ada).await?,
        vec!["getting_started", "complete_profile"]
    );

    app.travel(4.days());
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<OnboardingCheckIn>(&mail, &ada.email), 1);
    assert!(onboarding_kinds(&ada).await?.contains(&"check_in".to_owned()));

    Ok(())
}

#[laravel::test]
async fn onboarding_preference_controls_the_sequence(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let allowed = User::factory()
        .state(|user, _| user.email("allowed@example.com"))
        .create()
        .await?;
    let denied = User::factory()
        .state(|user, _| user.email("denied@example.com"))
        .create()
        .await?;
    NotificationPreferences::save_for(denied.id, false, true, false).await?;

    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<GettingStarted>(&mail, &allowed.email), 1);
    assert_eq!(onboarding_kinds(&allowed).await?, vec!["getting_started"]);
    assert_no_onboarding_email_to(&mail, &denied.email);
    assert!(onboarding_rows(&denied).await?.is_empty());

    NotificationPreferences::save_for(denied.id, false, true, true).await?;
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<GettingStarted>(&mail, &denied.email), 1);
    assert_eq!(onboarding_kinds(&denied).await?, vec!["getting_started"]);
    assert_eq!(queued_to::<GettingStarted>(&mail, &allowed.email), 1);

    Ok(())
}

#[laravel::test]
async fn a_missing_preference_suppresses_the_sequence(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let user_id = i64::try_from(ada.id).unwrap();
    db::query!("DELETE FROM notification_preferences WHERE user_id = {user_id}")
        .delete()
        .await?;

    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;

    assert_no_onboarding_email_to(&mail, &ada.email);
    assert!(onboarding_rows(&ada).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn a_step_exactly_48_hours_late_is_sent(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;

    app.travel(49.hours());
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<GettingStarted>(&mail, &ada.email), 1);
    assert_eq!(onboarding_kinds(&ada).await?, vec!["getting_started"]);

    Ok(())
}

#[laravel::test]
async fn at_most_one_step_is_sent_per_run_and_user(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;

    app.travel(3.days());
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<GettingStarted>(&mail, &ada.email), 0);
    assert_eq!(queued_to::<CompleteProfile>(&mail, &ada.email), 1);
    assert_eq!(queued_to::<InviteYourTeam>(&mail, &ada.email), 0);
    assert_eq!(onboarding_kinds(&ada).await?, vec!["complete_profile"]);

    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<InviteYourTeam>(&mail, &ada.email), 1);
    assert_eq!(onboarding_kinds(&ada).await?, vec!["complete_profile", "invite_team"]);

    Ok(())
}

#[laravel::test]
async fn steps_more_than_48_hours_late_are_skipped(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;

    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;
    assert_eq!(onboarding_kinds(&ada).await?, vec!["getting_started"]);

    app.travel(71.hours().minutes(1));
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<CompleteProfile>(&mail, &ada.email), 0);
    assert_eq!(queued_to::<InviteYourTeam>(&mail, &ada.email), 1);
    assert_eq!(onboarding_kinds(&ada).await?, vec!["getting_started", "invite_team"]);

    Ok(())
}

#[laravel::test]
async fn all_late_steps_are_skipped(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;

    app.travel(10.days());
    app::console::send_onboarding_emails().await?;

    assert_no_onboarding_email_to(&mail, &ada.email);
    assert!(onboarding_rows(&ada).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn two_concurrent_runs_send_no_duplicate(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;

    app.travel(1.hours());
    let (first, second) = tokio::join!(
        app::console::send_onboarding_emails(),
        app::console::send_onboarding_emails(),
    );
    assert!(first.is_ok(), "first concurrent run failed: {first:?}");
    assert!(second.is_ok(), "second concurrent run failed: {second:?}");

    assert_eq!(queued_to::<GettingStarted>(&mail, &ada.email), 1);
    assert_eq!(queued_to::<CompleteProfile>(&mail, &ada.email), 0);
    assert_eq!(onboarding_kinds(&ada).await?, vec!["getting_started"]);

    app.travel(23.hours());
    app::console::send_onboarding_emails().await?;

    assert_eq!(queued_to::<CompleteProfile>(&mail, &ada.email), 1);
    assert_eq!(
        onboarding_kinds(&ada).await?,
        vec!["getting_started", "complete_profile"]
    );

    Ok(())
}

#[laravel::test]
async fn two_concurrent_runs_after_a_send_send_nothing(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;

    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;
    let rows = onboarding_rows(&ada).await?;
    assert_eq!(rows.len(), 1);
    let claimed_at = rows[0].claimed_at;

    let (first, second) = tokio::join!(
        app::console::send_onboarding_emails(),
        app::console::send_onboarding_emails(),
    );
    assert!(first.is_ok(), "first concurrent run failed: {first:?}");
    assert!(second.is_ok(), "second concurrent run failed: {second:?}");

    assert_eq!(queued_to::<GettingStarted>(&mail, &ada.email), 1);
    assert_no_onboarding_email_to_except(&mail, &ada.email, "GettingStarted");
    let rows = onboarding_rows(&ada).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].claimed_at, claimed_at);

    Ok(())
}

fn assert_no_onboarding_email_to_except(mail: &MailFake, address: &str, allowed: &str) {
    for (name, count) in [
        ("GettingStarted", queued_to::<GettingStarted>(mail, address)),
        ("CompleteProfile", queued_to::<CompleteProfile>(mail, address)),
        ("InviteYourTeam", queued_to::<InviteYourTeam>(mail, address)),
        ("OnboardingCheckIn", queued_to::<OnboardingCheckIn>(mail, address)),
    ] {
        if name == allowed {
            assert_eq!(count, 1, "{name} was not queued once to {address}");
        } else {
            assert_eq!(count, 0, "{name} was queued to {address}");
        }
    }
}

/// The logger belongs to the whole process, so this file has one test that calls `init_logging`.
#[laravel::test(app = logging_app)]
async fn a_failure_for_one_user_does_not_stop_the_others(app: Application) -> laravel::Result<()> {
    let _ = fs::remove_dir_all(log_directory());
    fs::create_dir_all(log_directory())?;
    let logger = app.init_logging()?;
    let mail = mail::fake();

    let earlier = User::factory()
        .state(|user, _| user.email("secret-recipient"))
        .create()
        .await?;
    let later = User::factory()
        .state(|user, _| user.email("ada@example.com"))
        .create()
        .await?;

    app.travel(1.hours());
    let result = app::console::send_onboarding_emails().await;
    assert!(result.is_ok(), "the task failed: {result:?}");

    mail.assert_queued_where::<GettingStarted>(|sent| sent.has_to("ada@example.com"));
    assert_eq!(queued_to::<GettingStarted>(&mail, "ada@example.com"), 1);
    assert_eq!(queued_to::<GettingStarted>(&mail, "secret-recipient"), 0);
    assert_eq!(onboarding_kinds(&earlier).await?, vec!["getting_started"]);
    assert_eq!(onboarding_kinds(&later).await?, vec!["getting_started"]);

    drop(logger);
    let lines = read_log_lines();
    let _ = fs::remove_dir_all(log_directory());

    let failure = lines
        .iter()
        .find(|line| {
            line["level"] == "error"
                && line["message"] == "Onboarding email failed"
                && line["fields"]["user_id"] == earlier.id
        })
        .unwrap_or_else(|| panic!("expected onboarding failure log for user {} in {lines:?}", earlier.id));

    assert_eq!(failure["fields"]["user_id"], earlier.id);
    assert!(
        failure["fields"]["error"]
            .as_str()
            .is_some_and(|error| !error.is_empty()),
        "expected a non-empty error field: {failure:?}"
    );
    let serialized = failure.to_string();
    assert!(
        !serialized.contains("secret-recipient"),
        "the error log leaked the recipient email: {serialized}"
    );
    assert!(
        !serialized.contains("signature="),
        "the error log leaked a signed URL token: {serialized}"
    );
    assert!(
        !serialized.contains("token=") && !serialized.contains("Bearer "),
        "the error log leaked a token: {serialized}"
    );

    Ok(())
}

#[laravel::test(app = app_url_app)]
async fn links_use_app_url(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let team = current_team_of(&ada).await?;
    let app_name = laravel::config().app.name.clone();

    // Step 1: getting started.
    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;

    let dashboard_url = format!("{ORIGIN}/dashboard");
    assert_queued_email::<GettingStarted>(
        &mail,
        &ada.email,
        "Getting started",
        "Getting started",
        &format!("Hi Ada, your {app_name} account is ready. Open your dashboard to see your team and get started."),
        "Open your dashboard",
        &dashboard_url,
    );
    let sent = &mail.queued::<GettingStarted>()[0];
    assert_eq!(sent.mailable().dashboard_url, dashboard_url);
    assert_preferences_footer(sent, ORIGIN);

    // Step 2: complete your profile.
    app.travel(23.hours());
    app::console::send_onboarding_emails().await?;

    let profile_url = format!("{ORIGIN}/settings/profile");
    assert_queued_email::<CompleteProfile>(
        &mail,
        &ada.email,
        "Complete your profile",
        "Complete your profile",
        "Hi Ada, add a profile picture so your team knows who you are.",
        "Update your profile",
        &profile_url,
    );
    let sent = &mail.queued::<CompleteProfile>()[0];
    assert_eq!(sent.mailable().profile_url, profile_url);
    assert_preferences_footer(sent, ORIGIN);

    // Step 3: invite your team.
    app.travel(2.days());
    app::console::send_onboarding_emails().await?;

    let settings_url = format!("{ORIGIN}/teams/{}/settings", team.id);
    assert_queued_email::<InviteYourTeam>(
        &mail,
        &ada.email,
        "Invite your team",
        "Invite your team",
        &format!(
            "Hi Ada, you can invite people to {} by email from your team settings.",
            team.name
        ),
        "Open team settings",
        &settings_url,
    );
    let sent = &mail.queued::<InviteYourTeam>()[0];
    assert_eq!(sent.mailable().settings_url, settings_url);
    assert_preferences_footer(sent, ORIGIN);

    // Step 4: onboarding check in.
    app.travel(4.days());
    app::console::send_onboarding_emails().await?;

    assert_queued_email::<OnboardingCheckIn>(
        &mail,
        &ada.email,
        "Your first week",
        "Your first week",
        &format!("Hi Ada, you have had your {app_name} account for a week. Open your dashboard to see what is new."),
        "Go to your dashboard",
        &dashboard_url,
    );
    let sent = &mail.queued::<OnboardingCheckIn>()[0];
    assert_eq!(sent.mailable().dashboard_url, dashboard_url);
    assert_preferences_footer(sent, ORIGIN);

    Ok(())
}

fn assert_preferences_footer(sent: &mail::Email, origin: &str) {
    let preferences_url = format!("{origin}/settings/notifications");
    let html = sent.html().unwrap_or_else(|| panic!("missing HTML part"));
    let text = sent.text().unwrap_or_else(|| panic!("missing text part"));
    assert!(
        html.contains(&format!(r#"href="{preferences_url}""#)),
        "HTML missing footer link to `{preferences_url}`"
    );
    assert!(
        text.contains(&preferences_url),
        "text missing footer link to `{preferences_url}`"
    );
}
