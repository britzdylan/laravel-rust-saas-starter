use std::fs;
use std::path::PathBuf;

use app::mail::{
    AccountDeleted, ConfirmEmailChange, EmailChangeRequested, PasswordChanged, ResetYourPassword, VerifyYourEmail,
    Welcome,
};
use app::models::{NotificationPreferences, User};
use app::notifications::{NotificationKind, PreferenceKey, WelcomeNotice, queue_if_allowed, should_send};
use laravel::db;
use laravel::mail;
use laravel::notification;
use laravel::testing::prelude::*;
use serde_json::Value;

const ORIGIN: &str = "https://app.example.test:8443";
const PASSWORD: &str = "Secret123";

fn app_url_app() -> Application {
    app::testing::configure().with_env("APP_URL", ORIGIN).create()
}

fn log_directory() -> PathBuf {
    std::env::temp_dir().join(format!("app-notification-preference-logs-{}", std::process::id()))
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

#[laravel::test]
async fn new_users_get_the_documented_defaults(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();

    app.post("/register")
        .form([
            ("first_name", "Ada"),
            ("last_name", "Lovelace"),
            ("email", "ada@example.com"),
            ("password", PASSWORD),
            ("password_confirmation", PASSWORD),
        ])
        .await
        .assert_redirect();
    let registered = User::query()
        .filter(User::email.eq("ada@example.com"))
        .first_or_fail()
        .await?;
    let factory_user = User::factory().create().await?;

    for user in [&registered, &factory_user] {
        let preferences = NotificationPreferences::for_user(user.id)
            .await?
            .expect("a new user has notification preferences");
        assert!(!preferences.marketing);
        assert!(preferences.product_updates);
        assert!(preferences.onboarding);
        assert!(!should_send(user, NotificationKind::Marketing).await);
        assert!(should_send(user, NotificationKind::ProductUpdates).await);
        assert!(should_send(user, NotificationKind::Onboarding).await);
        assert_eq!(NotificationKind::Always.preference(), None);
        assert_eq!(NotificationKind::Marketing.preference(), Some(PreferenceKey::Marketing));
        assert_eq!(
            NotificationKind::ProductUpdates.preference(),
            Some(PreferenceKey::ProductUpdates)
        );
        assert_eq!(
            NotificationKind::Onboarding.preference(),
            Some(PreferenceKey::Onboarding)
        );
    }

    Ok(())
}

#[laravel::test]
async fn an_onboarding_preference_off_suppresses_both_channels(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let notifications = notification::fake();
    let user = User::factory().unverified().create().await?;
    NotificationPreferences::save_for(user.id, false, true, false).await?;

    app.post("/verify-email").acting_as(&user).await.assert_redirect();
    let link = mail.queued::<VerifyYourEmail>()[0].mailable().url.clone();

    app.get(&link).acting_as(&user).await.assert_redirect();
    let verified = User::find_or_fail(user.id).await?;
    assert!(verified.email_verified_at.is_some());

    mail.assert_queued_to::<VerifyYourEmail>(&user.email);
    notifications.assert_not_sent::<WelcomeNotice>();
    assert_eq!(mail.queued::<Welcome>().len(), 0);
    assert_eq!(
        db::query!("SELECT COUNT(*) FROM notifications").scalar::<i64>().await?,
        Some(0)
    );

    Ok(())
}

#[laravel::test]
async fn each_optional_preference_controls_its_notification_kind(_app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    // Each case turns on only the preference that matches `kind`.
    for (kind, marketing, product_updates, onboarding) in [
        (NotificationKind::Marketing, true, false, false),
        (NotificationKind::ProductUpdates, false, true, false),
        (NotificationKind::Onboarding, false, false, true),
    ] {
        let mailable = || Welcome {
            first_name: user.first_name.clone(),
            dashboard_url: "https://example.test/dashboard".to_owned(),
        };

        NotificationPreferences::save_for(user.id, marketing, product_updates, onboarding).await?;
        assert!(should_send(&user, kind).await, "enabled {kind:?}");
        let before = mail.queued::<Welcome>().len();
        queue_if_allowed(&user, kind, async || mail::to(&user).queue(mailable()).await).await?;
        assert_eq!(mail.queued::<Welcome>().len(), before + 1, "enabled {kind:?}");
        mail.assert_queued_to::<Welcome>(&user.email);

        NotificationPreferences::save_for(user.id, false, false, false).await?;
        assert!(!should_send(&user, kind).await, "disabled {kind:?}");
        let before = mail.queued::<Welcome>().len();
        queue_if_allowed(&user, kind, async || mail::to(&user).queue(mailable()).await).await?;
        assert_eq!(mail.queued::<Welcome>().len(), before, "disabled {kind:?}");
    }

    Ok(())
}

/// The logger belongs to the whole process, so this file has one test that calls `init_logging`.
#[laravel::test(app = logging_app)]
async fn a_missing_or_unreadable_preference_suppresses_optional_email(app: Application) -> laravel::Result<()> {
    let _ = fs::remove_dir_all(log_directory());
    fs::create_dir_all(log_directory())?;
    let logger = app.init_logging()?;
    let mail = mail::fake();
    let user = User::factory()
        .state(|user, _| user.email("secret-recipient@example.com"))
        .create()
        .await?;
    let user_id = i64::try_from(user.id).unwrap();

    db::query!("DELETE FROM notification_preferences WHERE user_id = {user_id}")
        .delete()
        .await?;

    assert!(!should_send(&user, NotificationKind::Onboarding).await);
    queue_if_allowed(&user, NotificationKind::Onboarding, async || {
        mail::to(&user)
            .queue(Welcome {
                first_name: user.first_name.clone(),
                dashboard_url: "https://example.test/dashboard".to_owned(),
            })
            .await
    })
    .await?;
    assert_eq!(mail.queued::<Welcome>().len(), 0);

    // A database error on the read also fails closed, and adds the `error` field to the warning.
    db::query!("ALTER TABLE notification_preferences RENAME TO notification_preferences_unreadable")
        .statement()
        .await?;
    assert!(!should_send(&user, NotificationKind::Marketing).await);
    queue_if_allowed(&user, NotificationKind::Marketing, async || {
        mail::to(&user)
            .queue(Welcome {
                first_name: user.first_name.clone(),
                dashboard_url: "https://example.test/dashboard".to_owned(),
            })
            .await
    })
    .await?;
    assert_eq!(mail.queued::<Welcome>().len(), 0);
    db::query!("ALTER TABLE notification_preferences_unreadable RENAME TO notification_preferences")
        .statement()
        .await?;

    drop(logger);
    let lines = read_log_lines();
    let _ = fs::remove_dir_all(log_directory());

    let warnings: Vec<&Value> = lines
        .iter()
        .filter(|line| {
            line["level"] == "warning" && line["fields"]["user_id"] == user.id && line["fields"]["kind"].is_string()
        })
        .collect();
    assert_eq!(warnings.len(), 4, "expected structured warnings in {lines:?}");
    for line in &warnings {
        if line["fields"]["kind"] == "Onboarding" {
            assert_eq!(line["message"], "notification preference is missing");
            assert!(line["fields"].get("error").is_none());
        } else {
            assert_eq!(line["fields"]["kind"], "Marketing");
            assert_eq!(line["message"], "could not read notification preference");
            assert!(line["fields"]["error"].as_str().is_some_and(|error| !error.is_empty()));
        }
    }
    for line in &warnings {
        let serialized = line.to_string();
        assert!(
            !serialized.contains(&user.email),
            "warning leaked the email address: {serialized}"
        );
        assert!(
            !serialized.contains("signature="),
            "warning leaked a token: {serialized}"
        );
    }

    Ok(())
}

#[laravel::test]
async fn account_and_security_emails_are_always_sent(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.post("/register")
        .form([
            ("first_name", "Ada"),
            ("last_name", "Lovelace"),
            ("email", "ada@example.com"),
            ("password", PASSWORD),
            ("password_confirmation", PASSWORD),
        ])
        .await
        .assert_redirect();
    let user = User::query()
        .filter(User::email.eq("ada@example.com"))
        .first_or_fail()
        .await?;
    NotificationPreferences::save_for(user.id, false, false, false).await?;

    // Resend verification.
    app.post("/verify-email").acting_as(&user).await.assert_redirect();
    let verify_url = mail.queued::<VerifyYourEmail>()[1].mailable().url.clone();
    assert!(verify_url.contains("signature="));

    // Verify email -> Welcome is suppressed by `onboarding = false`.
    app.get(&verify_url).acting_as(&user).await.assert_redirect();
    let verified = User::find_or_fail(user.id).await?;
    assert!(verified.email_verified_at.is_some());
    assert_eq!(mail.queued::<Welcome>().len(), 0);
    assert!(should_send(&verified, NotificationKind::Always).await);

    // Forgot password, then reset through the link.
    app.post("/forgot-password")
        .form([("email", "ada@example.com")])
        .await
        .assert_redirect();
    let reset = &mail.queued::<ResetYourPassword>()[0];
    assert!(reset.mailable().url.contains("signature=") || reset.mailable().url.contains("email="));
    let reset_token = reset.mailable().token.clone();
    app.post("/reset-password")
        .form([
            ("token", reset_token.as_str()),
            ("email", "ada@example.com"),
            ("password", "NewSecret123"),
            ("password_confirmation", "NewSecret123"),
        ])
        .await
        .assert_redirect();

    let session = app
        .post("/login")
        .form([("email", "ada@example.com"), ("password", "NewSecret123")])
        .await;
    session.assert_redirect();

    // Change password in settings.
    let changed = app
        .post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .form([
            ("current_password", "NewSecret123"),
            ("password", "FinalSecret123"),
            ("password_confirmation", "FinalSecret123"),
        ])
        .await;
    changed.assert_redirect();

    // Email change request and resend.
    app.post("/settings/email")
        .with_cookies_from(&changed)
        .from("/settings/email")
        .form([("email", "ada.new@example.com"), ("current_password", "FinalSecret123")])
        .await
        .assert_redirect();
    let pending = User::find_or_fail(user.id).await?;
    app.post("/settings/email/resend")
        .acting_as(&pending)
        .await
        .assert_redirect();

    // Account deletion.
    app.post("/settings/delete-account")
        .with_cookies_from(&changed)
        .from("/settings/delete-account")
        .form([("current_password", "FinalSecret123")])
        .await
        .assert_redirect();

    mail.assert_queued_times::<VerifyYourEmail>(2);
    mail.assert_queued_times::<ResetYourPassword>(1);
    mail.assert_queued_times::<PasswordChanged>(2);
    mail.assert_queued_times::<ConfirmEmailChange>(2);
    mail.assert_queued_times::<EmailChangeRequested>(1);
    mail.assert_queued_times::<AccountDeleted>(1);
    mail.assert_queued_times::<Welcome>(0);

    for sent in mail.queued::<VerifyYourEmail>() {
        assert_eq!(sent.subject(), "Verify your email address");
        assert!(sent.has_to(&user.email));
    }
    assert_eq!(mail.queued::<ResetYourPassword>()[0].subject(), "Reset your password");
    assert!(mail.queued::<ResetYourPassword>()[0].has_to(&user.email));
    for sent in mail.queued::<PasswordChanged>() {
        assert_eq!(sent.subject(), "Your password was changed");
        assert!(sent.has_to(&user.email));
    }
    for sent in mail.queued::<ConfirmEmailChange>() {
        assert_eq!(sent.subject(), "Confirm your new email address");
        assert!(sent.has_to("ada.new@example.com"));
        assert!(sent.mailable().url.contains("signature="));
    }
    assert_eq!(
        mail.queued::<EmailChangeRequested>()[0].subject(),
        "Email change requested"
    );
    assert!(mail.queued::<EmailChangeRequested>()[0].has_to(&user.email));
    assert_eq!(
        mail.queued::<AccountDeleted>()[0].subject(),
        "Your account has been deleted"
    );
    assert!(mail.queued::<AccountDeleted>()[0].has_to(&user.email));

    Ok(())
}

#[laravel::test]
async fn an_unreadable_preference_does_not_suppress_security_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;
    let user_id = i64::try_from(user.id).unwrap();

    db::query!("DELETE FROM notification_preferences WHERE user_id = {user_id}")
        .delete()
        .await?;

    assert!(should_send(&user, NotificationKind::Always).await);
    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();

    mail.assert_queued_to::<ResetYourPassword>(&user.email);
    assert_eq!(mail.queued::<ResetYourPassword>().len(), 1);

    Ok(())
}

#[laravel::test(app = app_url_app)]
async fn optional_email_footer_links_to_notification_settings(_app: Application) -> laravel::Result<()> {
    let link = format!("{ORIGIN}/settings/notifications");
    let app_name = laravel::config().app.name.clone();

    let emails = [
        mail::render(Welcome {
            first_name: "Ada".to_owned(),
            dashboard_url: format!("{ORIGIN}/dashboard"),
        })?,
        mail::render(VerifyYourEmail::new(format!("{ORIGIN}/verify-email/1/abc")))?,
        mail::render(ResetYourPassword::new(
            format!("{ORIGIN}/reset-password/tok123"),
            "tok123".to_owned(),
        ))?,
        mail::render(PasswordChanged {
            first_name: "Ada".to_owned(),
        })?,
        mail::render(AccountDeleted {
            first_name: "Ada".to_owned(),
        })?,
        mail::render(ConfirmEmailChange::new(format!(
            "{ORIGIN}/settings/email/confirm/1/tok456"
        )))?,
        mail::render(EmailChangeRequested {
            first_name: "Ada".to_owned(),
            new_email: "ada.new@example.com".to_owned(),
        })?,
    ];

    for email in emails {
        let html = email.html().unwrap();
        let text = email.text().unwrap();
        assert!(
            html.contains(&format!("&copy; {app_name}. All rights reserved.")),
            "{}: missing copyright",
            email.subject()
        );
        assert!(
            html.contains(&format!(r#"href="{link}""#)) && html.contains("Manage email preferences"),
            "{}: missing footer link in {html}",
            email.subject()
        );
        assert!(
            text.contains("Manage email preferences") && text.contains(&link),
            "{}: missing footer link in {text}",
            email.subject()
        );
    }

    Ok(())
}
