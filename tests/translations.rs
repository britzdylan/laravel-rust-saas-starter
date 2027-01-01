use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;

mod common;

use app::actions::account_deletion::{ClosureStep, ClosureSteps};
use app::actions::api_keys;
use app::actions::team_deletion::{TeamClosureStep, TeamClosureSteps};
use app::http::codes;
use app::http::handlers::{account_deletions, email_changes, notification_preferences, passwords, profiles};
use app::jobs::DeliverWebhook;
use app::lang::{PAGE_TEXTS, date, money, number};
use app::mail::{
    AccountDeleted, CompleteProfile, ConfirmEmailChange, EmailChangeRequested, GettingStarted, InviteYourTeam,
    OnboardingCheckIn, PasswordChanged, ResetYourPassword, TeamInvitation, VerifyYourEmail, WebhookDisabled, Welcome,
};
use app::models::{ApiKey, ApiKeyScope, Team, TeamMembership, TeamRole, User};
use laravel::http::client;
use laravel::http::client::Attachment;
use laravel::model::{create, joined};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::{db, lang, mail, queue, storage};
use serde_json::{Value, json};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// A valid 1×1 PNG image.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49,
    0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc, 0xcf, 0xc0, 0x50, 0x0f, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xa9, 0x8c,
    0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// The framework's messages that the forms show.
const FORM_MESSAGES: &[&str] = &[
    "The :attribute field must be true or false.",
    "The :attribute field confirmation does not match.",
    "These credentials do not match our records.",
    "The :attribute field must be a valid email address.",
    "The :attribute field must be a valid URL.",
    "The :attribute field must be a file of type: :values.",
    "The :attribute field must have one of the following extensions: :values.",
    "The :attribute field must not be greater than :max bytes.",
    "The :attribute field must not be greater than :max characters.",
    "The :attribute field must not be greater than :max kilobytes.",
    "The :attribute field must be at least :min characters.",
    "The :attribute field must contain at least one letter.",
    "The :attribute field must contain at least one uppercase and one lowercase letter.",
    "The :attribute field must contain at least one number.",
    "The :attribute field is required.",
    "The password is incorrect.",
    "This password reset token is invalid.",
    "The :attribute field must be a string.",
    "The :attribute has already been taken.",
    "The selected :attribute is invalid.",
];

/// The English texts that shadcn/ui writes in the source of its parts.
const PART_ENGLISH: [&str; 12] = [
    "Close",
    "Dismiss",
    "Previous",
    "Next",
    "More pages",
    "Go to previous page",
    "Go to next page",
    "Toggle Sidebar",
    "Sidebar",
    "Displays the mobile sidebar.",
    "Notifications",
    "Loading",
];

const THROTTLED: &str = "Too many login attempts. Please try again in :seconds seconds.";

/// The names of the fields of the forms.
const FIELDS: &[&str] = &[
    "avatar",
    "email",
    "events",
    "current password",
    "first name",
    "language",
    "last name",
    "marketing",
    "name",
    "onboarding",
    "password",
    "per page",
    "product updates",
    "remember",
    "role",
    "search",
    "sort",
    "token",
    "url",
];

/// A base folder with the application's own files, and with a German language made from the English
/// texts, so that a text that stays English is easy to see.
fn german_base() -> &'static Path {
    static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();

    DIRECTORY.get_or_init(|| {
        let directory = std::env::temp_dir().join(format!("translations-{}", std::process::id()));
        let mut german: BTreeMap<String, Value> = app_texts()
            .into_iter()
            .chain(FORM_MESSAGES.iter().chain(FIELDS).map(|&text| text.to_owned()))
            .map(|text| (text.clone(), json!(format!("[de] {text}"))))
            .collect();
        german.insert(":currency :amount".to_owned(), json!(":amount :currency"));
        german.insert(
            THROTTLED.to_owned(),
            json!({ "one": "[de] one second", "other": format!("[de] {THROTTLED}") }),
        );

        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(directory.join("lang")).unwrap();
        fs::write(directory.join("lang/de.json"), json!(german).to_string()).unwrap();
        for folder in ["public", "resources"] {
            symlink(Path::new(ROOT).join(folder), directory.join(folder)).unwrap();
        }

        directory
    })
}

fn with_german() -> Application {
    app::testing::configure()
        .with_config(|config, _| {
            config.app.base_path = german_base().to_owned();
        })
        .create()
}

#[laravel::test(app = with_german)]
async fn a_page_and_a_server_message_use_a_second_language(app: Application) {
    app.get("/login")
        .header("accept-language", "de-DE,de;q=0.9,en;q=0.8")
        .await
        .assert_see(r#"<html lang="de" dir="ltr">"#)
        .assert_inertia()
        .component("auth/Login")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| texts["Log in"] == "[de] Log in");

    app.post("/forgot-password")
        .header("accept-language", "de")
        .form([("email", "nobody@example.com")])
        .await
        .assert_session_has(
            "status",
            "[de] If that email has an account, we've sent it a password reset link.",
        );
}

/// A form's web path, its API path, and the input that both get.
type FormCase<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

/// The messages of each field, from the JSON body or from the session of a web form.
fn field_errors(response: &TestResponse) -> Value {
    match response.session("errors") {
        Some(forms) => forms["default"].clone(),
        None => response.json()["errors"].clone(),
    }
}

/// Each message as `(field, message)`.
fn messages_of(errors: &Value) -> Vec<(String, String)> {
    errors
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(field, messages)| {
            let messages = messages.as_array().into_iter().flatten();

            messages.map(|message| (field.clone(), message.as_str().unwrap().to_owned()))
        })
        .collect()
}

#[laravel::test(app = with_german)]
async fn each_field_error_of_each_form_uses_the_language(app: Application) -> laravel::Result<()> {
    let taken = User::factory().create().await?;
    let long = "a".repeat(300);
    let cases: [FormCase; 9] = [
        ("/register", "/api/auth/register", &[]),
        (
            "/register",
            "/api/auth/register",
            &[
                ("first_name", &long),
                ("last_name", &long),
                ("email", &taken.email),
                ("password", "x"),
                ("password_confirmation", "y"),
            ],
        ),
        (
            "/register",
            "/api/auth/register",
            &[
                ("email", "nope"),
                ("password", "1234567890"),
                ("password_confirmation", "1234567890"),
            ],
        ),
        ("/login", "/api/auth/login", &[]),
        ("/login", "/api/auth/login", &[("email", "nope")]),
        ("/forgot-password", "/api/auth/forgot-password", &[]),
        ("/forgot-password", "/api/auth/forgot-password", &[("email", &long)]),
        ("/reset-password", "/api/auth/reset-password", &[]),
        ("/reset-password", "/api/auth/reset-password", &[("password", &long)]),
    ];
    let mut all = Vec::new();

    for (web, api, input) in cases {
        let body: BTreeMap<&str, &str> = input.iter().copied().collect();
        let page = app.post(web).header("accept-language", "de").form(input.to_vec()).await;
        let json = app.post(api).header("accept-language", "de").json(&body).await;

        let errors = field_errors(&page);
        assert_eq!(errors, field_errors(&json), "{web} and {api} differ");
        assert!(!messages_of(&errors).is_empty(), "{web} has no errors");
        all.extend(messages_of(&errors));
    }

    let user = User::factory().create().await?;
    let profile_long = "a".repeat(31);
    let profile_cases: [&[(&str, &str)]; 3] = [
        &[],
        &[("first_name", &profile_long), ("last_name", &profile_long)],
        &[("first_name", "Ada"), ("last_name", "Lovelace"), ("language", "fr")],
    ];

    for input in profile_cases {
        let body: BTreeMap<&str, &str> = input.iter().copied().collect();
        let page = app
            .post("/settings/profile")
            .acting_as(&user)
            .header("accept-language", "de")
            .form(input.to_vec())
            .await;
        let json = app
            .patch("/api/auth/profile")
            .acting_as(&user)
            .header("accept-language", "de")
            .json(&body)
            .await;

        let errors = field_errors(&page);
        assert_eq!(
            errors,
            field_errors(&json),
            "/settings/profile and /api/auth/profile differ"
        );
        assert!(!messages_of(&errors).is_empty(), "/settings/profile has no errors");
        all.extend(messages_of(&errors));
    }

    // A browser form sends only text, so wrong types come from the API.
    let wrong_types = app
        .post("/api/auth/login")
        .header("accept-language", "de")
        .json(json!({ "email": 5, "password": true, "remember": "maybe" }))
        .await;
    all.extend(messages_of(&field_errors(&wrong_types)));

    // Notification preferences accept booleans on both the web form and the JSON endpoint.
    let page = app
        .post("/settings/notifications")
        .acting_as(&user)
        .from("/settings/notifications")
        .header("accept-language", "de")
        .form([("marketing", "maybe"), ("product_updates", "1"), ("onboarding", "1")])
        .await;
    let json = app
        .patch("/api/auth/notification-preferences")
        .acting_as(&user)
        .header("accept-language", "de")
        .json(json!({ "marketing": "maybe" }))
        .await;
    let errors = field_errors(&page);
    assert_eq!(
        errors,
        field_errors(&json),
        "/settings/notifications and /api/auth/notification-preferences differ"
    );
    assert!(
        !messages_of(&errors).is_empty(),
        "/settings/notifications has no errors"
    );
    all.extend(messages_of(&errors));

    // Webhook validation messages are web-only (no API endpoint).
    let webhook_team = Team::factory().named("Acme").owner(&user).create().await?;
    let webhook_path = format!("/teams/{}/webhooks", webhook_team.id);
    let page = app
        .post(&webhook_path)
        .acting_as(&user)
        .from(&webhook_path)
        .header("accept-language", "de")
        .form([("url", "not-a-url"), ("events[]", "member.removed")])
        .await;
    all.extend(messages_of(&field_errors(&page)));

    // Avatar upload validation messages are web-only (no API endpoint).
    let _disk = storage::fake("local")?;
    let avatar_cases = [
        Attachment::from_data(b"not an image".to_vec(), "fake.jpg"),
        Attachment::from_data(PNG.to_vec(), "notes.txt"),
        Attachment::fake("big.png", 1025),
    ];
    for file in avatar_cases {
        let page = app
            .post("/settings/profile/avatar")
            .acting_as(&user)
            .header("accept-language", "de")
            .attach("avatar", file)
            .await;
        all.extend(messages_of(&field_errors(&page)));
    }

    for (field, message) in &all {
        let name = format!("[de] {}", field.replace('_', " "));

        assert!(
            message.starts_with("[de] ") && message.contains(&name),
            "{field}: {message}"
        );
    }

    // Each message of the list must show in at least one of these answers.
    for text in FORM_MESSAGES.iter().filter(|text| text.contains(":attribute")) {
        let after = text.split_once(":attribute").unwrap().1;
        let words = after.split(':').next().unwrap();

        assert!(
            all.iter().any(|(_, message)| message.contains(words)),
            "no form shows `{text}`"
        );
    }

    Ok(())
}

#[laravel::test(app = with_german)]
async fn sign_in_and_reset_errors_use_the_language(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let sign_in = async || {
        let response = app
            .post("/login")
            .header("accept-language", "de")
            .form([("email", user.email.as_str()), ("password", "wrong")])
            .await;

        messages_of(&field_errors(&response)).remove(0).1
    };

    assert_eq!(sign_in().await, "[de] These credentials do not match our records.");

    for _ in 0..4 {
        sign_in().await;
    }

    let throttled = sign_in().await;
    assert!(
        throttled.starts_with("[de] Too many login attempts. Please try again in "),
        "{throttled}"
    );

    let reset = app
        .post("/reset-password")
        .header("accept-language", "de")
        .form([
            ("token", "not-a-token"),
            ("email", user.email.as_str()),
            ("password", "NewSecret123"),
            ("password_confirmation", "NewSecret123"),
        ])
        .await;
    assert_eq!(
        field_errors(&reset),
        json!({ "email": ["[de] This password reset token is invalid."] })
    );

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_password_page_and_its_errors_use_the_language(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let user = User::factory()
        .state(|user, _| user.locale("de").password("Secret123"))
        .create()
        .await?;

    app.get("/settings/password")
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_inertia()
        .component("settings/Password")
        .satisfies("translations", |texts: Value| {
            for text in [
                "Password",
                "Current password",
                "New password",
                "Confirm password",
                "Change password",
                "Your other sessions will be signed out.",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    let session = app
        .post("/login")
        .header("accept-language", "en")
        .form([("email", user.email.as_str()), ("password", "Secret123")])
        .await;
    session.assert_redirect();

    let wrong = app
        .post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .header("accept-language", "en")
        .form([
            ("current_password", "Wrong12345"),
            ("password", "Changed456"),
            ("password_confirmation", "Changed456"),
        ])
        .await;
    wrong
        .assert_invalid(&["current_password"])
        .assert_invalid_messages(&[("current_password", "[de] The password is incorrect.")]);

    app.post("/settings/password")
        .with_cookies_from(&wrong)
        .from("/settings/password")
        .header("accept-language", "en")
        .form([
            ("current_password", "Secret123"),
            ("password", "Changed456"),
            ("password_confirmation", "Changed456"),
        ])
        .await
        .assert_redirect_to_route(passwords::edit, ())
        .assert_session_has("status", "[de] Your password has been changed.");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_delete_account_page_and_its_errors_use_the_language(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .locale("de")
                .password("Secret123")
        })
        .create()
        .await?;

    let page = app
        .get("/settings/delete-account")
        .acting_as(&user)
        .header("accept-language", "en")
        .await;
    page.assert_head().title("[de] Delete account · Laravel");
    page.assert_inertia()
        .component("settings/DeleteAccount")
        .satisfies("translations", |texts: Value| {
            for text in [
                "Delete account",
                "Permanently delete your account and all of its data.",
                "This action cannot be undone. Your account and all of its data will be permanently deleted.",
                "Current password",
                "Cancel",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    let session = app
        .post("/login")
        .header("accept-language", "en")
        .form([("email", user.email.as_str()), ("password", "Secret123")])
        .await;
    session.assert_redirect();

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .header("accept-language", "en")
        .form([("current_password", "Wrong12345")])
        .await
        .assert_invalid(&["current_password"])
        .assert_invalid_messages(&[("current_password", "[de] The password is incorrect.")]);

    let failing: ClosureStep = Arc::new(|_context| Box::pin(async { Err(laravel::Error::msg("closure step failed")) }));
    app.swap(ClosureSteps(vec![("failing", failing)]));

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .header("accept-language", "en")
        .form([("current_password", "Secret123")])
        .await
        .assert_redirect_to_route(account_deletions::edit, ())
        .assert_session_has("status", "[de] We couldn't delete your account. Please try again.");

    app.swap(ClosureSteps::default());

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .header("accept-language", "en")
        .form([("current_password", "Secret123")])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "[de] Your account has been deleted.");

    mail.assert_queued_where::<AccountDeleted>(|sent| sent.subject() == "[de] Your account has been deleted");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_only_owner_account_deletion_error_uses_the_language(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let ada = User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .locale("de")
                .password("Secret123")
        })
        .create()
        .await?;
    let grace = User::factory()
        .state(|user, _| user.first_name("Grace").last_name("Hopper").locale("en"))
        .create()
        .await?;
    let _acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    app.post("/settings/delete-account")
        .acting_as(&ada)
        .from("/settings/delete-account")
        .header("accept-language", "en")
        .form([("current_password", "Secret123")])
        .await
        .assert_redirect_to_route(account_deletions::edit, ())
        .assert_session_has(
            "status",
            "[de] You are the only owner of a team with other members. Add another owner or delete the team before you delete your account.",
        );

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_email_change_page_and_emails_use_the_language(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .email("ada@example.com")
                .locale("de")
                .password("Secret123")
        })
        .create()
        .await?;

    let page = app
        .get("/settings/email")
        .acting_as(&user)
        .header("accept-language", "en")
        .await;
    page.assert_head().title("[de] Email · Laravel");
    page.assert_inertia()
        .component("settings/Email")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| {
            for text in [
                "Email",
                "Change your email address. Your current address stays active until you confirm the new one.",
                "Current email: :email",
                "Pending email: :email",
                "New email",
                "Current password",
                "Request email change",
                "Resend confirmation",
                "Cancel request",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    let session = app
        .post("/login")
        .header("accept-language", "en")
        .form([("email", user.email.as_str()), ("password", "Secret123")])
        .await;
    session.assert_redirect();

    app.post("/settings/email")
        .with_cookies_from(&session)
        .from("/settings/email")
        .header("accept-language", "en")
        .form([("email", "ada.new@example.com"), ("current_password", "Wrong12345")])
        .await
        .assert_invalid(&["current_password"])
        .assert_invalid_messages(&[("current_password", "[de] The password is incorrect.")]);

    app.post("/settings/email")
        .with_cookies_from(&session)
        .from("/settings/email")
        .header("accept-language", "en")
        .form([("email", "ada@example.com"), ("current_password", "Secret123")])
        .await
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[(
            "email",
            "[de] The new email address must be different from your current email address.",
        )]);

    app.post("/settings/email")
        .with_cookies_from(&session)
        .from("/settings/email")
        .header("accept-language", "en")
        .form([("email", "ada.new@example.com"), ("current_password", "Secret123")])
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "[de] We sent a confirmation link to your new email address.");

    let name = laravel::config().app.name.clone();
    let confirm = &mail.queued::<ConfirmEmailChange>()[0];
    assert_eq!(confirm.subject(), "[de] Confirm your new email address");
    assert_eq!(untranslated(confirm.html().unwrap(), &name), Vec::<&str>::new());
    let confirm_text = confirm.text().unwrap();
    for expected in [
        "[de] Confirm your new email address",
        "[de] Confirm email address",
        "[de] If the button doesn't work, paste this URL into your browser:",
        "[de] All rights reserved.",
    ] {
        assert!(
            confirm_text.contains(expected),
            "ConfirmEmailChange text missing `{expected}`"
        );
    }

    let notice = &mail.queued::<EmailChangeRequested>()[0];
    assert_eq!(notice.subject(), "[de] Email change requested");
    assert_eq!(untranslated(notice.html().unwrap(), &name), Vec::<&str>::new());
    let notice_text = notice.text().unwrap();
    for expected in ["[de] Email change requested", "[de] All rights reserved."] {
        assert!(
            notice_text.contains(expected),
            "EmailChangeRequested text missing `{expected}`"
        );
    }

    let link = confirm.mailable().url.clone();

    app.post("/settings/email/resend")
        .with_cookies_from(&session)
        .header("accept-language", "en")
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "[de] We sent a new confirmation link to your new email address.",
        );

    let resent_link = mail.queued::<ConfirmEmailChange>()[1].mailable().url.clone();
    assert_ne!(link, resent_link);

    app.delete("/settings/email")
        .with_cookies_from(&session)
        .header("accept-language", "en")
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "[de] Your email change request has been cancelled.");

    app.get(&resent_link)
        .with_cookies_from(&session)
        .header("accept-language", "en")
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "[de] That email change link has expired or is invalid. Please request a new one.",
        );

    app.post("/settings/email")
        .with_cookies_from(&session)
        .from("/settings/email")
        .header("accept-language", "en")
        .form([("email", "taken.new@example.com"), ("current_password", "Secret123")])
        .await
        .assert_redirect_to_route(email_changes::edit, ());
    let taken_link = mail.queued::<ConfirmEmailChange>()[2].mailable().url.clone();
    User::factory()
        .state(|u, _| u.email("taken.new@example.com"))
        .create()
        .await?;
    app.get(&taken_link)
        .with_cookies_from(&session)
        .header("accept-language", "en")
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "[de] That email address is already taken. Please request a different one.",
        );

    app.post("/settings/email")
        .with_cookies_from(&session)
        .from("/settings/email")
        .header("accept-language", "en")
        .form([("email", "ada.final@example.com"), ("current_password", "Secret123")])
        .await
        .assert_redirect_to_route(email_changes::edit, ());
    let final_link = mail.queued::<ConfirmEmailChange>()[3].mailable().url.clone();
    app.get(&final_link)
        .with_cookies_from(&session)
        .header("accept-language", "en")
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "[de] Your email address has been changed.");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_profile_page_and_its_errors_use_the_language(app: Application) -> laravel::Result<()> {
    let user = User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").password("Secret123"))
        .create()
        .await?;

    app.get("/settings/profile")
        .acting_as(&user)
        .header("accept-language", "de")
        .await
        .assert_inertia()
        .component("settings/Profile")
        .equals("locale", "de")
        .equals(
            "languages",
            json!([
                { "code": "en", "name": "English" },
                { "code": "de", "name": "Deutsch" }
            ]),
        )
        .satisfies("translations", |texts: Value| {
            for text in [
                "Profile",
                "Update your name and language.",
                "First name",
                "Last name",
                "Language",
                "Save",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    app.post("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .header("accept-language", "de")
        .form([("first_name", ""), ("last_name", "")])
        .await
        .assert_redirect_to("/settings/profile")
        .assert_invalid(&["first_name", "last_name"])
        .assert_invalid_messages(&[
            ("first_name", "[de] The [de] first name field is required."),
            ("last_name", "[de] The [de] last name field is required."),
        ]);

    app.post("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .header("accept-language", "de")
        .form([("first_name", "Grace"), ("last_name", "Hopper"), ("language", "de")])
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "[de] Your profile has been saved.");

    let saved = User::find_or_fail(user.id).await?;
    assert_eq!(saved.first_name, "Grace");
    assert_eq!(saved.last_name, "Hopper");
    assert_eq!(saved.locale.as_deref(), Some("de"));

    app.get("/settings/profile")
        .acting_as(&saved)
        .header("accept-language", "en")
        .await
        .assert_see(r#"<html lang="de" dir="ltr">"#)
        .assert_inertia()
        .component("settings/Profile")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| {
            for text in ["Profile", "Update your name and language.", "Language", "Save"] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    let api_user = User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace"))
        .create()
        .await?;

    app.patch("/api/auth/profile")
        .acting_as(&api_user)
        .json(json!({ "first_name": "Ada", "last_name": "Lovelace", "language": "de" }))
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_AUTH_UPDATE_PROFILE",
            "data": { "locale": "de" },
        }));

    let updated = User::find_or_fail(api_user.id).await?;
    assert_eq!(updated.locale.as_deref(), Some("de"));

    let fr_user = User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace"))
        .create()
        .await?;

    app.post("/settings/profile")
        .acting_as(&fr_user)
        .from("/settings/profile")
        .header("accept-language", "de")
        .form([("first_name", "Grace"), ("last_name", "Hopper"), ("language", "fr")])
        .await
        .assert_redirect_to("/settings/profile")
        .assert_invalid(&["language"])
        .assert_invalid_messages(&[("language", "[de] The selected [de] language is invalid.")]);

    app.patch("/api/auth/profile")
        .acting_as(&fr_user)
        .header("accept-language", "de")
        .json(json!({ "first_name": "Grace", "last_name": "Hopper", "language": "fr" }))
        .await
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "E_VALIDATION_ERROR", "status": 422 }))
        .assert_invalid(&["language"])
        .assert_invalid_messages(&[("language", "[de] The selected [de] language is invalid.")]);

    let unchanged = User::find_or_fail(fr_user.id).await?;
    assert_eq!(unchanged.first_name, "Ada");
    assert_eq!(unchanged.last_name, "Lovelace");
    assert_eq!(unchanged.locale, fr_user.locale);

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_notification_preferences_page_and_messages_use_the_language(app: Application) -> laravel::Result<()> {
    let user = User::factory().state(|user, _| user.locale("de")).create().await?;

    let page = app
        .get("/settings/notifications")
        .acting_as(&user)
        .header("accept-language", "en")
        .await;
    page.assert_head().title("[de] Notifications · Laravel");
    page.assert_inertia()
        .component("settings/Notifications")
        .equals("locale", "de")
        .equals(
            "preferences",
            json!({ "marketing": false, "product_updates": true, "onboarding": true }),
        )
        .satisfies("translations", |texts: Value| {
            for text in [
                "Notifications",
                "Choose which optional emails you receive.",
                "Marketing",
                "News, offers and announcements.",
                "Product updates",
                "New features and improvements.",
                "Onboarding",
                "Guides to help you get started.",
                "Security and account emails are always sent.",
                "Save",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    app.post("/settings/notifications")
        .acting_as(&user)
        .from("/settings/notifications")
        .header("accept-language", "en")
        .form([("marketing", "1"), ("product_updates", "1"), ("onboarding", "1")])
        .await
        .assert_redirect_to_route(notification_preferences::edit, ())
        .assert_session_has("status", "[de] Your notification preferences have been saved.");

    app.get("/api/auth/notification-preferences")
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_AUTH_NOTIFICATION_PREFERENCES",
            "data": { "marketing": true, "product_updates": true, "onboarding": true },
        }));

    app.patch("/api/auth/notification-preferences")
        .acting_as(&user)
        .header("accept-language", "en")
        .json(json!({ "marketing": false, "onboarding": false }))
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_AUTH_UPDATE_NOTIFICATION_PREFERENCES",
            "data": { "marketing": false, "product_updates": true, "onboarding": false },
        }));

    let invalid = app
        .post("/settings/notifications")
        .acting_as(&user)
        .from("/settings/notifications")
        .header("accept-language", "en")
        .form([("marketing", "maybe"), ("product_updates", "1"), ("onboarding", "1")])
        .await;
    assert_eq!(
        field_errors(&invalid),
        json!({ "marketing": ["[de] The [de] marketing field must be true or false."] })
    );

    let invalid_json = app
        .patch("/api/auth/notification-preferences")
        .acting_as(&user)
        .header("accept-language", "en")
        .json(json!({ "marketing": "maybe" }))
        .await;
    invalid_json
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "E_VALIDATION_ERROR", "status": 422 }));
    assert_eq!(
        field_errors(&invalid_json),
        json!({ "marketing": ["[de] The [de] marketing field must be true or false."] })
    );

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_team_pages_and_messages_use_the_language(app: Application) -> laravel::Result<()> {
    let user = User::factory().state(|user, _| user.locale("de")).create().await?;
    let acme = Team::factory().named("Acme").owner(&user).create().await?;

    let create = app
        .get("/teams/create")
        .acting_as(&user)
        .header("accept-language", "en")
        .await;
    create.assert_head().title("[de] Create team · Laravel");
    create
        .assert_inertia()
        .component("teams/Create")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| {
            for text in [
                "Create team",
                "Delete team",
                "Team menu",
                "Team name",
                "Team settings",
                "Teams",
                "This action cannot be undone. All members will lose access to this team.",
                "This is your personal team. It cannot be deleted.",
                "Save",
                "Cancel",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    app.get(format!("/teams/{}/settings", acme.id))
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_head()
        .title("[de] Team settings · Laravel");
    app.get(format!("/teams/{}/settings", acme.id))
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_inertia()
        .component("teams/Settings");

    app.post("/teams")
        .acting_as(&user)
        .from("/teams/create")
        .header("accept-language", "en")
        .form([("name", "")])
        .await
        .assert_redirect_to("/teams/create")
        .assert_invalid(&["name"])
        .assert_invalid_messages(&[("name", "[de] The [de] name field is required.")]);

    app.post(format!("/teams/{}/settings", acme.id))
        .acting_as(&user)
        .from(&format!("/teams/{}/settings", acme.id))
        .header("accept-language", "en")
        .form([("name", "")])
        .await
        .assert_redirect_to(format!("/teams/{}/settings", acme.id))
        .assert_invalid(&["name"])
        .assert_invalid_messages(&[("name", "[de] The [de] name field is required.")]);

    app.post(format!("/teams/{}/settings", acme.id))
        .acting_as(&user)
        .from(&format!("/teams/{}/settings", acme.id))
        .header("accept-language", "en")
        .form([("name", "Acme Inc")])
        .await
        .assert_redirect_to(format!("/teams/{}/settings", acme.id))
        .assert_session_has("status", "[de] Your team has been saved.");

    // The personal team and Acme make two owned teams.
    for index in 0..8 {
        Team::factory()
            .named(format!("Team {index}"))
            .owner(&user)
            .create()
            .await?;
    }

    app.post("/teams")
        .acting_as(&user)
        .from("/teams/create")
        .header("accept-language", "en")
        .form([("name", "Eleventh")])
        .await
        .assert_redirect_to("/teams/create")
        .assert_invalid(&["name"])
        .assert_invalid_messages(&[("name", "[de] You can own at most 10 teams.")]);

    let failing: TeamClosureStep =
        Arc::new(|_context| Box::pin(async { Err(laravel::Error::msg("closure step failed")) }));
    app.swap(TeamClosureSteps(vec![("failing", failing)]));

    app.delete(format!("/teams/{}/settings", acme.id))
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(format!("/teams/{}/settings", acme.id))
        .assert_session_has("status", "[de] We couldn't delete your team. Please try again.");

    app.swap(TeamClosureSteps::default());

    app.delete(format!("/teams/{}/settings", acme.id))
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "[de] The team has been deleted.");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_api_key_texts_use_the_language(app: Application) -> laravel::Result<()> {
    let user = User::factory().state(|user, _| user.locale("de")).create().await?;
    let acme = Team::factory().named("Acme").owner(&user).create().await?;
    let team_id = acme.id;
    let settings = format!("/teams/{team_id}/settings");
    let api_keys_url = format!("/teams/{team_id}/api-keys");

    let page = app
        .get(&settings)
        .acting_as(&user)
        .header("accept-language", "en")
        .await;
    page.assert_inertia()
        .component("teams/Settings")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| {
            for text in [
                "API keys",
                "Name",
                "Scopes",
                "Read",
                "Write",
                "Create API key",
                "Revoke",
                "Revoke API key",
                "This key will stop working immediately.",
                "New API key",
                "Copy this key now. It will not be shown again.",
                "Created :date",
                "Last used :date",
                "Never used",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"), "page text `{text}`");
            }

            true
        });

    app.post(&api_keys_url)
        .acting_as(&user)
        .from(&settings)
        .header("accept-language", "en")
        .form([("name", "CI"), ("scopes[]", "read")])
        .await
        .assert_redirect_to(&settings)
        .assert_session_has("status", "[de] The API key has been created.");

    let name = "CI";
    let key_id: i64 = db::query!("SELECT id FROM api_keys WHERE team_id = {team_id} AND name = {name}")
        .scalar::<i64>()
        .await?
        .ok_or_else(|| laravel::Error::msg("missing api key"))?;

    app.delete(format!("/teams/{team_id}/api-keys/{key_id}"))
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(&settings)
        .assert_session_has("status", "[de] The API key has been revoked.");

    app.post(&api_keys_url)
        .acting_as(&user)
        .from(&settings)
        .header("accept-language", "en")
        .form([("name", "No scopes")])
        .await
        .assert_redirect_to(&settings)
        .assert_invalid(&["scopes"])
        .assert_invalid_messages(&[("scopes", "[de] Choose at least one scope.")]);

    for index in 0..10 {
        let key_name = format!("Key {index}");
        app.post(&api_keys_url)
            .acting_as(&user)
            .from(&settings)
            .header("accept-language", "en")
            .form([("name", key_name.as_str()), ("scopes[]", "read")])
            .await
            .assert_redirect_to(&settings)
            .assert_session_has("status", "[de] The API key has been created.");
    }

    app.post(&api_keys_url)
        .acting_as(&user)
        .from(&settings)
        .header("accept-language", "en")
        .form([("name", "Eleventh"), ("scopes[]", "read")])
        .await
        .assert_redirect_to(&settings)
        .assert_invalid(&["name"])
        .assert_invalid_messages(&[("name", "[de] You can have at most 10 API keys per team.")]);

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_api_key_codes_use_the_language(app: Application) -> laravel::Result<()> {
    app.get("/login")
        .header("accept-language", "de")
        .await
        .assert_inertia()
        .satisfies("codes", |codes: Value| {
            assert_eq!(codes["M_TEAM"], "[de] This is the team of the API key.");
            assert_eq!(
                codes["E_API_KEY_SCOPE_MISSING"],
                "[de] This API key does not have permission to do this."
            );
            assert_eq!(codes["E_BILLING"], "[de] The billing service is not available.");
            true
        });

    let user = User::factory().state(|user, _| user.locale("de")).create().await?;
    let acme = Team::factory().named("Acme").owner(&user).create().await?;

    let make_key = async |name: &str, scopes: &[ApiKeyScope]| -> laravel::Result<String> {
        let new = api_keys::new_key().await?;
        let scopes = scopes.to_vec();
        create!(ApiKey {
            team_id: acme.id,
            created_by: user.id,
            name: name,
            key_hash: &new.key_hash,
            scopes: &scopes,
            last_used_at: None::<Timestamp>,
        })
        .await?;

        Ok(new.plain_text)
    };

    let read = make_key("CI", &[ApiKeyScope::Read]).await?;
    let write_only = make_key("Writer", &[ApiKeyScope::Write]).await?;

    let response = app
        .get("/api/v1/team")
        .header("accept-language", "de")
        .header("authorization", format!("Bearer {read}"))
        .await;
    response.assert_ok();
    assert_eq!(response.json()["message"], "M_TEAM");

    let response = app
        .get("/api/v1/team")
        .header("accept-language", "de")
        .header("authorization", format!("Bearer {write_only}"))
        .await;
    response.assert_forbidden();
    assert_eq!(response.json()["message"], "E_API_KEY_SCOPE_MISSING");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_member_page_and_messages_use_the_language(app: Application) -> laravel::Result<()> {
    let app_name = laravel::config().app.name.clone();
    let ada = User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .email("ada@example.com")
                .locale("de")
                .password("Secret123")
        })
        .create()
        .await?;
    let grace = User::factory()
        .state(|user, _| {
            user.first_name("Grace")
                .last_name("Hopper")
                .email("grace@example.com")
                .locale("de")
                .password("Secret123")
        })
        .create()
        .await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let members_url = format!("/teams/{}/members", acme.id);
    let grace_url = format!("/teams/{}/members/{}", acme.id, grace.id);
    let ada_url = format!("/teams/{}/members/{}", acme.id, ada.id);

    let page = app
        .get(&members_url)
        .acting_as(&ada)
        .header("accept-language", "en")
        .await;
    page.assert_head().title(&format!("[de] Members · {app_name}"));
    page.assert_inertia()
        .component("teams/Members")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| {
            for text in [
                "Members",
                "Owner",
                "Member",
                "Make member",
                "Make owner",
                "Remove",
                "Leave team",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    app.patch(&grace_url)
        .acting_as(&ada)
        .from(&members_url)
        .header("accept-language", "en")
        .form([("role", "admin")])
        .await
        .assert_redirect_to(&members_url)
        .assert_invalid(&["role"])
        .assert_invalid_messages(&[("role", "[de] The selected [de] role is invalid.")]);

    app.patch(&grace_url)
        .acting_as(&ada)
        .header("accept-language", "en")
        .form([("role", "owner")])
        .await
        .assert_redirect_to(&members_url)
        .assert_session_has("status", "[de] The member's role has been changed.");

    app.patch(&grace_url)
        .acting_as(&ada)
        .header("accept-language", "en")
        .form([("role", "member")])
        .await
        .assert_redirect_to(&members_url)
        .assert_session_has("status", "[de] The member's role has been changed.");

    app.delete(&grace_url)
        .acting_as(&ada)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(&members_url)
        .assert_session_has("status", "[de] The member has been removed.");

    app.patch(&ada_url)
        .acting_as(&ada)
        .header("accept-language", "en")
        .form([("role", "member")])
        .await
        .assert_redirect_to(&members_url)
        .assert_session_has("status", "[de] The last owner cannot become a member.");

    app.delete(&ada_url)
        .acting_as(&ada)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(&members_url)
        .assert_session_has("status", "[de] The last owner cannot be removed.");

    app.delete(format!("/teams/{}/membership", acme.id))
        .acting_as(&ada)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(&members_url)
        .assert_session_has("status", "[de] The last owner cannot leave the team.");

    let beta = Team::factory().named("Beta").owner(&ada).owner(&grace).create().await?;
    app.delete(format!("/teams/{}/membership", beta.id))
        .acting_as(&ada)
        .header("accept-language", "en")
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "[de] You left the team.");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_invitation_page_email_and_messages_use_the_inviter_language(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .email("ada@example.com")
                .locale("de")
                .password("Secret123")
        })
        .create()
        .await?;
    let _existing = User::factory()
        .state(|user, _| {
            user.first_name("Grace")
                .last_name("Hopper")
                .email("grace@example.com")
                .locale("en")
                .password("Secret123")
        })
        .create()
        .await?;
    let hedy = User::factory()
        .state(|user, _| {
            user.first_name("Hedy")
                .last_name("Lamarr")
                .email("hedy@example.com")
                .locale("de")
                .password("Secret123")
        })
        .create()
        .await?;
    let linus = User::factory()
        .state(|user, _| {
            user.first_name("Linus")
                .last_name("Torvalds")
                .email("linus@example.com")
                .locale("de")
                .password("Secret123")
        })
        .create()
        .await?;
    let acme = Team::factory().named("Acme").owner(&owner).create().await?;
    let team_id = acme.id;
    let settings = format!("/teams/{team_id}/settings");
    let invitations_url = format!("/teams/{team_id}/invitations");
    let app_name = laravel::config().app.name.clone();
    let app_url = laravel::config().app.url.trim_end_matches('/').to_owned();

    let assert_german_invitation = |address: &str| {
        mail.assert_queued_where::<TeamInvitation>(|sent| {
            sent.has_to(address)
                && sent.subject() == "[de] You're invited to join a team"
                && sent.mailable().team_name == "Acme"
                && sent.mailable().days == 7
                && sent.mailable().url.starts_with(&format!("{app_url}/invitations/"))
                && sent.html().is_some_and(|html| {
                    untranslated(html, &app_name).is_empty()
                        && html.contains("[de] Join Acme")
                        && html.contains("[de] You have been invited to join Acme.")
                        && html.contains("[de] Accept invitation")
                        && html.contains("[de] This link expires in 7 days.")
                        && html.contains("[de] If the button doesn&#039;t work, paste this URL into your browser:")
                        && html.contains("[de] All rights reserved.")
                })
                && sent.text().is_some_and(|text| {
                    text.contains("[de] You have been invited to join Acme.")
                        && text.contains("[de] Accept invitation")
                        && text.contains("[de] This link expires in 7 days.")
                        && text.contains("[de] If the button doesn't work, paste this URL into your browser:")
                        && text.contains("[de] All rights reserved.")
                })
        });
        assert!(
            mail.sent::<TeamInvitation>().is_empty(),
            "TeamInvitation was sent synchronously"
        );
    };

    let page = app
        .get(&settings)
        .acting_as(&owner)
        .header("accept-language", "en")
        .await;
    page.assert_head().title(&format!("[de] Team settings · {app_name}"));
    page.assert_inertia()
        .component("teams/Settings")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| {
            for text in ["Invitations", "Email", "Send invitation", "Resend", "Cancel"] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    app.post(&invitations_url)
        .acting_as(&owner)
        .from(&settings)
        .header("accept-language", "en")
        .form([("email", "new@example.com")])
        .await
        .assert_redirect_to(&settings)
        .assert_session_has("status", "[de] The invitation has been sent.");
    assert_german_invitation("new@example.com");

    app.post(&invitations_url)
        .acting_as(&owner)
        .from(&settings)
        .header("accept-language", "en")
        .form([("email", "Grace@Example.com")])
        .await
        .assert_redirect_to(&settings)
        .assert_session_has("status", "[de] The invitation has been sent.");
    assert_german_invitation("grace@example.com");

    app.post(&invitations_url)
        .acting_as(&owner)
        .from(&settings)
        .header("accept-language", "en")
        .form([("email", "grace@example.com")])
        .await
        .assert_redirect_to(&settings)
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[(
            "email",
            "[de] An invitation has already been sent to this email address.",
        )]);

    app.post(&invitations_url)
        .acting_as(&owner)
        .from(&settings)
        .header("accept-language", "en")
        .form([("email", "ada@example.com")])
        .await
        .assert_redirect_to(&settings)
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "[de] This person is already a member of this team.")]);

    // The invitation bucket allows six POSTs for one owner each minute.
    app.travel(1.minute());

    let long = format!(
        "{}@{}.{}.{}.{}.com",
        "a".repeat(10),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(63),
        "e".repeat(48)
    );
    for (email, message) in [
        ("", "[de] The [de] email field is required."),
        (
            "not-an-email",
            "[de] The [de] email field must be a valid email address.",
        ),
        (
            long.as_str(),
            "[de] The [de] email field must not be greater than 254 characters.",
        ),
    ] {
        app.post(&invitations_url)
            .acting_as(&owner)
            .from(&settings)
            .header("accept-language", "en")
            .form([("email", email)])
            .await
            .assert_redirect_to(&settings)
            .assert_invalid(&["email"])
            .assert_invalid_messages(&[("email", message)]);
    }

    let email = "grace@example.com";
    let grace_id: i64 = db::query!("SELECT id FROM invitations WHERE team_id = {team_id} AND email = {email}")
        .scalar::<i64>()
        .await?
        .ok_or_else(|| laravel::Error::msg("missing invitation"))?;
    app.post(format!("/teams/{team_id}/invitations/{grace_id}/resend"))
        .acting_as(&owner)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(&settings)
        .assert_session_has("status", "[de] The invitation has been sent again.");
    assert_german_invitation("grace@example.com");

    let email = "new@example.com";
    let new_id: i64 = db::query!("SELECT id FROM invitations WHERE team_id = {team_id} AND email = {email}")
        .scalar::<i64>()
        .await?
        .ok_or_else(|| laravel::Error::msg("missing invitation"))?;
    app.delete(format!("/teams/{team_id}/invitations/{new_id}"))
        .acting_as(&owner)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(&settings)
        .assert_session_has("status", "[de] The invitation has been cancelled.");

    // Accept page texts and accept status in German.
    app.post(&invitations_url)
        .acting_as(&owner)
        .from(&settings)
        .header("accept-language", "en")
        .form([("email", "hedy@example.com")])
        .await
        .assert_redirect_to(&settings)
        .assert_session_has("status", "[de] The invitation has been sent.");
    assert_german_invitation("hedy@example.com");

    let hedy_url = mail
        .queued::<TeamInvitation>()
        .into_iter()
        .rev()
        .find(|sent| sent.has_to("hedy@example.com"))
        .ok_or_else(|| laravel::Error::msg("missing Hedy email"))?
        .mailable()
        .url
        .clone();
    let hedy_path = common::path_of(&hedy_url);
    let hedy_accept = format!("{hedy_path}/accept");

    let page = app
        .get(&hedy_path)
        .acting_as(&hedy)
        .header("accept-language", "en")
        .await;
    page.assert_head().title(&format!("[de] Join Acme · {app_name}"));
    page.assert_inertia()
        .component("invitations/Show")
        .equals("locale", "de")
        .equals("team_name", "Acme")
        .equals("accept_url", hedy_accept.as_str())
        .equals("decline_url", format!("{hedy_path}/decline").as_str())
        .satisfies("translations", |texts: Value| {
            for text in [
                "Join :team",
                "You have been invited to join :team.",
                "Accept invitation",
                "Decline",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    app.post(&hedy_accept)
        .acting_as(&hedy)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(format!("/teams/{team_id}/dashboard"))
        .assert_session_has("status", "[de] You joined Acme.");

    // Decline status in German.
    app.post(&invitations_url)
        .acting_as(&owner)
        .from(&settings)
        .header("accept-language", "en")
        .form([("email", "linus@example.com")])
        .await
        .assert_redirect_to(&settings)
        .assert_session_has("status", "[de] The invitation has been sent.");
    assert_german_invitation("linus@example.com");

    let linus_url = mail
        .queued::<TeamInvitation>()
        .into_iter()
        .rev()
        .find(|sent| sent.has_to("linus@example.com"))
        .ok_or_else(|| laravel::Error::msg("missing Linus email"))?
        .mailable()
        .url
        .clone();
    let linus_path = common::path_of(&linus_url);
    app.post(format!("{linus_path}/decline"))
        .acting_as(&linus)
        .header("accept-language", "en")
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "[de] You declined the invitation.");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_plan_texts_use_the_language(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = User::factory()
        .state(|user, _| user.email("ada@example.com").locale("de"))
        .create()
        .await?;
    let member = User::factory()
        .state(|user, _| user.email("bea@example.com").locale("de"))
        .create()
        .await?;
    let grace = User::factory()
        .state(|user, _| user.email("grace@example.com").locale("de"))
        .create()
        .await?;
    let third = User::factory()
        .state(|user, _| user.email("third@example.com").locale("de"))
        .create()
        .await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&owner)
        .member(&member)
        .create()
        .await?;
    let settings = format!("/teams/{}/settings", acme.id);
    let invitations_url = format!("/teams/{}/invitations", acme.id);

    app.get("/login")
        .header("accept-language", "de")
        .await
        .assert_inertia()
        .satisfies("codes", |codes: Value| {
            assert_eq!(
                codes["E_PLAN_REQUIRED"],
                "[de] Your plan does not include this feature."
            );
            true
        });

    app.post(&invitations_url)
        .acting_as(&owner)
        .from(&settings)
        .header("accept-language", "en")
        .form([("email", "grace@example.com")])
        .await
        .assert_redirect_to(&settings)
        .assert_session_has("status", "[de] The invitation has been sent.");

    let link = mail
        .queued::<TeamInvitation>()
        .into_iter()
        .rev()
        .find(|sent| sent.has_to("grace@example.com"))
        .ok_or_else(|| laravel::Error::msg("missing the invitation email to Grace"))?
        .mailable()
        .url
        .clone();
    let path = common::path_of(&link);

    acme.users()
        .attach((&third, joined!(TeamMembership { role: TeamRole::Member })))
        .await?;

    app.post(&invitations_url)
        .acting_as(&owner)
        .from(&settings)
        .header("accept-language", "en")
        .form([("email", "new@example.com")])
        .await
        .assert_redirect_to(&settings)
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "[de] This team has reached its member limit.")]);

    app.post(format!("{path}/accept"))
        .acting_as(&grace)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(&path)
        .assert_session_has("status", "[de] This team has reached its member limit.");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_avatar_messages_use_the_language(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let user = User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").locale("de"))
        .create()
        .await?;

    app.get("/settings/profile")
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_inertia()
        .component("settings/Profile")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| {
            for text in [
                "Avatar",
                "JPEG or PNG, up to 1 MB.",
                "Profile picture",
                "Upload avatar",
                "Remove avatar",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .header("accept-language", "en")
        .form([] as [(&str, &str); 0])
        .await
        .assert_invalid(&["avatar"])
        .assert_invalid_messages(&[("avatar", "[de] The [de] avatar field is required.")]);

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .header("accept-language", "en")
        .attach("avatar", Attachment::from_data(b"not an image".to_vec(), "fake.jpg"))
        .await
        .assert_invalid(&["avatar"])
        .assert_invalid_messages(&[("avatar", "[de] The [de] avatar field must be a file of type: jpg, png.")]);

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .header("accept-language", "en")
        .attach("avatar", Attachment::from_data(PNG.to_vec(), "notes.txt"))
        .await
        .assert_invalid(&["avatar"])
        .assert_invalid_messages(&[(
            "avatar",
            "[de] The [de] avatar field must have one of the following extensions: jpg, jpeg, png.",
        )]);

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .header("accept-language", "en")
        .attach("avatar", Attachment::fake("big.png", 1025))
        .await
        .assert_invalid(&["avatar"])
        .assert_invalid_messages(&[(
            "avatar",
            "[de] The [de] avatar field must not be greater than 1024 kilobytes.",
        )]);

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .header("accept-language", "en")
        .attach("avatar", Attachment::fake_image("photo.png", 16, 16))
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "[de] Your avatar has been updated.");

    app.delete("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .header("accept-language", "en")
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "[de] Your avatar has been removed.");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_browser_language_is_used_when_the_application_has_it(app: Application) {
    for (header, locale) in [
        ("fr, de;q=0.5", "de"),
        ("de;q=0.2, en-GB;q=0.9", "en"),
        ("fr", "en"),
        ("de;q=0", "en"),
    ] {
        app.get("/login")
            .header("accept-language", header)
            .await
            .assert_inertia()
            .equals("locale", locale);
    }
}

#[laravel::test(app = with_german)]
async fn the_user_setting_wins_over_the_browser(app: Application) -> laravel::Result<()> {
    let german = User::factory().state(|user, _| user.locale("de")).create().await?;
    let unsupported = User::factory().state(|user, _| user.locale("fr")).create().await?;

    app.get(dashboard_of(&german).await?)
        .acting_as(&german)
        .header("accept-language", "en")
        .await
        .assert_inertia()
        .equals("locale", "de");

    app.get(dashboard_of(&unsupported).await?)
        .acting_as(&unsupported)
        .header("accept-language", "de")
        .await
        .assert_inertia()
        .equals("locale", "de");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn registration_stores_the_browser_language(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();

    app.post("/register")
        .header("accept-language", "de")
        .form([
            ("first_name", "Ada"),
            ("last_name", "Lovelace"),
            ("email", "ada@example.com"),
            ("password", "Secret123"),
            ("password_confirmation", "Secret123"),
        ])
        .await
        .assert_redirect();

    let user = User::query()
        .filter(User::email.eq("ada@example.com"))
        .first_or_fail()
        .await?;

    assert_eq!(user.locale.as_deref(), Some("de"));

    Ok(())
}

#[laravel::test(app = with_german)]
async fn queued_email_uses_the_language_in_its_data(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let german = User::factory()
        .unverified()
        .state(|user, _| user.locale("de"))
        .create()
        .await?;
    let unset = User::factory().unverified().create().await?;

    // Each browser asks for the other language. The email must not follow it.
    for (user, browser) in [(&german, "en"), (&unset, "de")] {
        app.post("/verify-email").acting_as(user).await.assert_redirect();
        let link = mail.queued::<VerifyYourEmail>().pop().unwrap().mailable().url.clone();

        app.get(&link)
            .acting_as(user)
            .header("accept-language", browser)
            .await
            .assert_redirect();
    }

    mail.assert_queued_where::<Welcome>(|sent| {
        sent.has_to(&german.email)
            && sent.subject() == "[de] Welcome aboard"
            && sent.html().is_some_and(|html| {
                html.contains("[de] Go to your dashboard") && html.contains("[de] All rights reserved.")
            })
    });
    mail.assert_queued_where::<Welcome>(|sent| sent.has_to(&unset.email) && sent.subject() == "Welcome aboard");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_webhook_pages_messages_and_email_use_the_second_language(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let app_name = laravel::config().app.name.clone();
    let app_url = laravel::config().app.url.trim_end_matches('/').to_owned();
    let user = User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .email("ada@example.com")
                .locale("de")
        })
        .create()
        .await?;
    let acme = Team::factory().named("Acme").owner(&user).create().await?;
    let team_id = acme.id;
    let webhooks = format!("/teams/{team_id}/webhooks");
    let first_url = "https://93.184.216.34/hook";

    let page = app
        .get(&webhooks)
        .acting_as(&user)
        .header("accept-language", "en")
        .await;
    page.assert_head().title(&format!("[de] Webhooks · {app_name}"));
    page.assert_inertia()
        .component("teams/Webhooks")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| {
            for text in [
                "Webhooks",
                "Add webhook",
                "URL",
                "Events",
                "Enabled",
                "Disabled",
                "Signing secret",
                "Edit",
                "Send test",
                "Delete",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    app.post(&webhooks)
        .acting_as(&user)
        .from(&webhooks)
        .header("accept-language", "en")
        .form([("url", first_url), ("events[]", "member.removed"), ("enabled", "1")])
        .await
        .assert_redirect_to(&webhooks)
        .assert_session_has("status", "[de] The webhook endpoint has been created.");

    let created_url = first_url.to_owned();
    let endpoint_id: u64 =
        db::query!("SELECT id FROM webhook_endpoints WHERE team_id = {team_id} AND url = {created_url}")
            .scalar::<u64>()
            .await?
            .ok_or_else(|| laravel::Error::msg("missing created endpoint"))?;
    let edit = format!("/teams/{team_id}/webhooks/{endpoint_id}/edit");

    let edit_page = app.get(&edit).acting_as(&user).header("accept-language", "en").await;
    edit_page
        .assert_head()
        .title(&format!("[de] Edit webhook · {app_name}"));
    edit_page
        .assert_inertia()
        .component("teams/WebhookEdit")
        .equals("locale", "de")
        .satisfies("translations", |texts: Value| {
            for text in ["Edit webhook", "URL", "Events", "Enabled", "Save"] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    app.post(&webhooks)
        .acting_as(&user)
        .from(&webhooks)
        .header("accept-language", "en")
        .form([("url", "not-a-url"), ("events[]", "member.removed")])
        .await
        .assert_redirect_to(&webhooks)
        .assert_invalid(&["url"])
        .assert_invalid_messages(&[("url", "[de] The [de] url field must be a valid URL.")]);

    app.post(&webhooks)
        .acting_as(&user)
        .from(&webhooks)
        .header("accept-language", "en")
        .form([("url", "https://93.184.216.34/next"), ("enabled", "1")])
        .await
        .assert_redirect_to(&webhooks)
        .assert_invalid(&["events"])
        .assert_invalid_messages(&[("events", "[de] Choose at least one event.")]);

    app.post(&webhooks)
        .acting_as(&user)
        .from(&webhooks)
        .header("accept-language", "en")
        .form([
            ("url", "https://93.184.216.34/next"),
            ("events[]", "member.created"),
            ("enabled", "1"),
        ])
        .await
        .assert_redirect_to(&webhooks)
        .assert_invalid(&["events"])
        .assert_invalid_messages(&[("events", "[de] The selected events is invalid.")]);

    let second_url = "https://93.184.216.34/hook2";
    app.post(format!("/teams/{team_id}/webhooks/{endpoint_id}"))
        .acting_as(&user)
        .header("accept-language", "en")
        .form([("url", second_url), ("events[]", "member.removed"), ("enabled", "1")])
        .await
        .assert_redirect_to(&webhooks)
        .assert_session_has("status", "[de] The webhook endpoint has been saved.");

    let ok = client::fake().with("*", 200);
    app.post(format!("/teams/{team_id}/webhooks/{endpoint_id}/test"))
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(&webhooks)
        .assert_session_has("status", "[de] A test webhook has been queued.");
    drop(ok);

    let delivery_id: u64 = {
        let _queue = queue::fake();
        app.post(format!("/teams/{team_id}/webhooks/{endpoint_id}/test"))
            .acting_as(&user)
            .header("accept-language", "en")
            .await
            .assert_redirect_to(&webhooks)
            .assert_session_has("status", "[de] A test webhook has been queued.");
        db::query!("SELECT id FROM webhook_deliveries WHERE endpoint_id = {endpoint_id} ORDER BY id DESC LIMIT 1")
            .scalar::<u64>()
            .await?
            .ok_or_else(|| laravel::Error::msg("missing test delivery"))?
    };
    let failing = client::fake().with("*", 500);
    app.job(DeliverWebhook { delivery_id })
        .attempt(1)
        .await
        .assert_released_after(10.seconds());
    app.job(DeliverWebhook { delivery_id })
        .attempt(2)
        .await
        .assert_released_after(60.seconds());
    app.job(DeliverWebhook { delivery_id })
        .attempt(3)
        .await
        .assert_succeeded();
    drop(failing);

    let queued = mail.queued::<WebhookDisabled>();
    assert_eq!(queued.len(), 1);
    let sent = &queued[0];
    assert!(sent.has_to(&user.email));
    assert_eq!(sent.subject(), "[de] A webhook endpoint was turned off");
    let html = sent.html().expect("HTML part");
    let text = sent.text().expect("text part");
    assert_eq!(untranslated(html, &app_name), Vec::<&str>::new());
    for expected in [
        "[de] Webhook endpoint turned off",
        "[de] A webhook endpoint for Acme stopped working after repeated failures and was turned off.",
        "[de] Open webhooks",
    ] {
        assert!(html.contains(expected), "HTML missing `{expected}`");
        assert!(text.contains(expected), "text missing `{expected}`");
    }
    let webhooks_url = format!("{app_url}/teams/{team_id}/webhooks");
    assert_eq!(sent.mailable().team_name, "Acme");
    assert_eq!(sent.mailable().webhooks_url, webhooks_url);
    assert!(html.contains(&webhooks_url));
    assert!(text.contains(&webhooks_url));

    app.delete(format!("/teams/{team_id}/webhooks/{endpoint_id}"))
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_redirect_to(&webhooks)
        .assert_session_has("status", "[de] The webhook endpoint has been deleted.");

    Ok(())
}

/// The pieces of text that a reader sees in an HTML email, without the ones that no language changes
/// and the ones from the language file.
fn untranslated<'a>(html: &'a str, app_name: &str) -> Vec<&'a str> {
    let body = html.split_once("</style>").map_or(html, |(_, body)| body);

    body.split('<')
        .filter_map(|piece| Some(piece.split_once('>')?.1.trim()))
        .filter(|text| !["", "&nbsp;", app_name].contains(text))
        .filter(|text| !text.contains("[de]") && !text.starts_with("http"))
        .collect()
}

fn assert_german_onboarding_email(
    name: &str,
    sent: &mail::Email,
    subject: &str,
    heading: &str,
    body: &str,
    button: &str,
    app_name: &str,
) {
    assert_eq!(sent.subject(), format!("[de] {subject}"), "{name}: subject");
    let html = sent.html().unwrap_or_else(|| panic!("{name}: missing HTML part"));
    assert_eq!(
        untranslated(html, app_name),
        Vec::<&str>::new(),
        "{name}: untranslated HTML text"
    );
    let text = sent.text().unwrap_or_else(|| panic!("{name}: missing text part"));
    for expected in [
        format!("[de] {heading}"),
        format!("[de] {body}"),
        format!("[de] {button}"),
        "[de] All rights reserved.".to_owned(),
        "[de] Manage email preferences".to_owned(),
    ] {
        assert!(html.contains(&expected), "{name}: HTML missing `{expected}`");
        assert!(text.contains(&expected), "{name}: text missing `{expected}`");
    }
}

#[laravel::test(app = with_german)]
async fn the_onboarding_emails_use_the_reader_language(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let app_name = laravel::config().app.name.clone();
    let ada = User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .email("ada@example.com")
                .locale("de")
        })
        .create()
        .await?;
    let team = {
        let saved = User::find_or_fail(ada.id).await?;
        saved
            .current_team()
            .await?
            .ok_or_else(|| laravel::Error::msg("the user has no current team"))?
            .0
    };

    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;
    let sent = &mail.queued::<GettingStarted>()[0];
    assert_german_onboarding_email(
        "GettingStarted",
        sent,
        "Getting started",
        "Getting started",
        &format!("Hi Ada, your {app_name} account is ready. Open your dashboard to see your team and get started."),
        "Open your dashboard",
        &app_name,
    );

    app.travel(23.hours());
    app::console::send_onboarding_emails().await?;
    let sent = &mail.queued::<CompleteProfile>()[0];
    assert_german_onboarding_email(
        "CompleteProfile",
        sent,
        "Complete your profile",
        "Complete your profile",
        "Hi Ada, add a profile picture so your team knows who you are.",
        "Update your profile",
        &app_name,
    );

    app.travel(2.days());
    app::console::send_onboarding_emails().await?;
    let sent = &mail.queued::<InviteYourTeam>()[0];
    assert_german_onboarding_email(
        "InviteYourTeam",
        sent,
        "Invite your team",
        "Invite your team",
        &format!(
            "Hi Ada, you can invite people to {} by email from your team settings.",
            team.name
        ),
        "Open team settings",
        &app_name,
    );

    app.travel(4.days());
    app::console::send_onboarding_emails().await?;
    let sent = &mail.queued::<OnboardingCheckIn>()[0];
    assert_german_onboarding_email(
        "OnboardingCheckIn",
        sent,
        "Your first week",
        "Your first week",
        &format!("Hi Ada, you have had your {app_name} account for a week. Open your dashboard to see what is new."),
        "Go to your dashboard",
        &app_name,
    );

    let unset = User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").email("unset@example.com"))
        .create()
        .await?;

    app.travel(1.hours());
    app::console::send_onboarding_emails().await?;

    let sent = mail
        .queued::<GettingStarted>()
        .into_iter()
        .find(|sent| sent.has_to(&unset.email))
        .ok_or_else(|| laravel::Error::msg("missing English GettingStarted email"))?;
    assert_eq!(sent.subject(), "Getting started");
    let html = sent.html().unwrap_or_else(|| panic!("missing HTML part"));
    assert!(
        html.contains(&format!(
            "Hi Ada, your {app_name} account is ready. Open your dashboard to see your team and get started."
        )),
        "the unset locale user did not get the English body"
    );
    assert!(!html.contains("[de] "), "the unset locale user got another language");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn each_email_shows_only_the_readers_language(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory()
        .unverified()
        .state(|user, _| user.locale("de"))
        .create()
        .await?;

    // The browser asks for English each time. The emails must not follow it.
    app.post("/forgot-password")
        .header("accept-language", "en")
        .form([("email", user.email.as_str())])
        .await;

    let token = mail.queued::<ResetYourPassword>()[0].mailable().token.clone();

    app.post("/reset-password")
        .header("accept-language", "en")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "NewSecret123"),
            ("password_confirmation", "NewSecret123"),
        ])
        .await
        .assert_redirect();

    app.post("/verify-email")
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_session_has("status", "[de] We've sent you a new verification link.");

    let link = mail.queued::<VerifyYourEmail>()[0].mailable().url.clone();

    app.get(&link)
        .acting_as(&user)
        .header("accept-language", "en")
        .await
        .assert_session_has("status", "[de] Your email is verified.");

    let session = app
        .post("/login")
        .header("accept-language", "en")
        .form([("email", user.email.as_str()), ("password", "NewSecret123")])
        .await;
    session.assert_redirect();

    let changed = app
        .post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .header("accept-language", "en")
        .form([
            ("current_password", "NewSecret123"),
            ("password", "AnotherSecret123"),
            ("password_confirmation", "AnotherSecret123"),
        ])
        .await;
    changed.assert_redirect();

    let name = laravel::config().app.name.clone();
    let check = |subject: &str, html: Option<&str>, text: Option<&str>, required: &[&str]| {
        assert!(subject.starts_with("[de] "), "{subject}");
        assert_eq!(untranslated(html.unwrap(), &name), Vec::<&str>::new(), "{subject}");
        let text = text.unwrap();
        assert!(
            text.contains("[de] All rights reserved."),
            "{subject}: text missing translated footer"
        );
        for expected in required {
            assert!(text.contains(expected), "{subject}: text missing `{expected}`");
        }
    };

    let sent = &mail.queued::<ResetYourPassword>()[0];
    check(
        sent.subject(),
        sent.html(),
        sent.text(),
        &[
            "[de] Reset password",
            "[de] If the button doesn't work, paste this URL into your browser:",
        ],
    );
    let sent = &mail.queued::<PasswordChanged>()[0];
    check(
        sent.subject(),
        sent.html(),
        sent.text(),
        &["[de] Your password was changed"],
    );
    assert_eq!(mail.queued::<PasswordChanged>().len(), 2);
    let sent = &mail.queued::<PasswordChanged>()[1];
    check(
        sent.subject(),
        sent.html(),
        sent.text(),
        &["[de] Your password was changed"],
    );
    let sent = &mail.queued::<VerifyYourEmail>()[0];
    check(
        sent.subject(),
        sent.html(),
        sent.text(),
        &[
            "[de] Verify email address",
            "[de] If the button doesn't work, paste this URL into your browser:",
        ],
    );
    let sent = &mail.queued::<Welcome>()[0];
    check(
        sent.subject(),
        sent.html(),
        sent.text(),
        &["[de] Welcome,", "[de] Go to your dashboard"],
    );

    app.post("/settings/delete-account")
        .with_cookies_from(&changed)
        .from("/settings/delete-account")
        .header("accept-language", "en")
        .form([("current_password", "AnotherSecret123")])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "[de] Your account has been deleted.");

    let sent = &mail.queued::<AccountDeleted>()[0];
    assert_eq!(sent.subject(), "[de] Your account has been deleted");
    check(
        sent.subject(),
        sent.html(),
        sent.text(),
        &["[de] All of your data and active sessions have been removed."],
    );

    Ok(())
}

#[laravel::test(app = with_german)]
async fn status_messages_and_the_error_page_use_the_language(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await;

    let token = mail.queued::<ResetYourPassword>()[0].mailable().token.clone();

    app.post("/reset-password")
        .header("accept-language", "de")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "NewSecret123"),
            ("password_confirmation", "NewSecret123"),
        ])
        .await
        .assert_session_has("status", "[de] Your password has been reset.");

    app.get(format!("/verify-email/{}/not-the-hash", user.id))
        .acting_as(&user)
        .header("accept-language", "de")
        .await
        .assert_session_has(
            "status",
            "[de] That verification link has expired or is invalid. Please request a new one.",
        );

    app.get("/no-such-page")
        .header("accept-language", "de")
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .satisfies("translations", |texts: Value| texts["Not Found"] == "[de] Not Found");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn a_page_behind_sign_in_gets_the_texts_of_the_parts_in_the_language(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(dashboard_of(&user).await?)
        .acting_as(&user)
        .header("accept-language", "de")
        .await
        .assert_inertia()
        .component("Dashboard")
        .satisfies("translations", |texts: Value| {
            for text in [
                "Sidebar",
                "Toggle Sidebar",
                "Notifications",
                "Close",
                "Dismiss",
                "Close menu",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"));
            }

            true
        });

    Ok(())
}

#[laravel::test(app = with_german)]
async fn the_notification_inbox_texts_use_the_language(app: Application) -> laravel::Result<()> {
    let ada = User::factory().state(|user, _| user.locale("de")).create().await?;

    for (kind, data, at) in [
        ("welcome", json!({}), "2026-12-20 23:30:00+00"),
        ("password_changed", json!({}), "2026-12-21 23:30:00+00"),
        ("team_invitation", json!({ "team_id": 42 }), "2026-12-22 23:30:00+00"),
    ] {
        let user_id = ada.id;
        db::query!(
            "INSERT INTO notifications (user_id, type, data, created_at, updated_at) \
             VALUES ({user_id}, {kind}, {data}, {at}::timestamp, {at}::timestamp)"
        )
        .insert()
        .await?;
    }

    app.get(dashboard_of(&ada).await?)
        .acting_as(&ada)
        .header("accept-language", "en")
        .await
        .assert_inertia()
        .equals("locale", "de")
        .equals("unread_count", 3)
        .satisfies("translations", |texts: Value| {
            for text in [
                "Notifications",
                "Mark all as read",
                "Mark as read",
                "You have no unread notifications.",
                "We could not load this.",
            ] {
                assert_eq!(texts[text], format!("[de] {text}"), "page text `{text}`");
            }

            true
        })
        .satisfies("codes", |texts: Value| {
            assert_eq!(texts["M_NOTIFICATIONS"], "[de] These are your unread notifications.");
            assert_eq!(
                texts["M_NOTIFICATION_READ"],
                "[de] The notification has been marked as read."
            );
            assert_eq!(
                texts["M_NOTIFICATIONS_READ_ALL"],
                "[de] All notifications have been marked as read."
            );

            true
        });

    let response = app
        .get("/api/notifications")
        .acting_as(&ada)
        .header("accept-language", "en")
        .await;
    response.assert_ok();
    assert_eq!(response.json()["message"], "M_NOTIFICATIONS");
    assert_eq!(response.json()["data"]["unread_count"], 3);

    let items = response.json()["data"]["notifications"].as_array().unwrap().clone();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["title"], "[de] Team invitation");
    assert_eq!(items[0]["body"], "[de] You have been invited to join a team.");
    assert_eq!(items[0]["url"], "/teams/42");
    assert_eq!(items[0]["created_at"], "22. Dezember 2026");

    assert_eq!(items[1]["title"], "[de] Your password was changed");
    assert_eq!(
        items[1]["body"],
        "[de] If you didn't make this change, reset your password again right away and contact support."
    );
    assert_eq!(items[1]["url"], "/settings/password");
    assert_eq!(items[1]["created_at"], "21. Dezember 2026");

    assert_eq!(items[2]["title"], "[de] Welcome aboard");
    assert_eq!(
        items[2]["body"],
        "[de] Your email address is verified and your account is ready to use."
    );
    assert_eq!(items[2]["url"], "/dashboard");
    assert_eq!(items[2]["created_at"], "20. Dezember 2026");

    Ok(())
}

#[laravel::test(app = with_german)]
async fn numbers_dates_and_money_follow_the_language() {
    let at = "2026-12-22T23:30:00Z".parse().unwrap();
    let formats = || {
        [
            number(1_234_567),
            date(at),
            money(123_450, "EUR"),
            money(500, "JPY"),
            money(1_500, "KWD"),
        ]
    };

    lang::set_locale("en");
    assert_eq!(
        formats(),
        ["1,234,567", "December 22, 2026", "EUR 1,234.50", "JPY 500", "KWD 1.500"]
    );

    lang::set_locale("de");
    assert_eq!(
        formats(),
        ["1.234.567", "22. Dezember 2026", "1.234,50 EUR", "500 JPY", "1,500 KWD"]
    );
}

#[test]
fn every_language_file_translates_each_text() {
    for path in files(&Path::new(ROOT).join("lang")) {
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }

        let texts: BTreeMap<String, Value> = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();

        assert_eq!(
            untranslated_texts(&app_texts(), &texts),
            Vec::<String>::new(),
            "{}",
            path.display()
        );
    }
}

#[test]
fn every_translation_call_has_a_literal_text_and_the_right_parameters() {
    let mut found = Vec::new();

    for (name, source) in sources() {
        found.extend(problems(&name, &source));

        if name.ends_with(".tsx") {
            found.extend(fixed_attributes(&name, &source));
        }
    }

    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn pages_get_exactly_the_texts_that_they_show() {
    let shown: BTreeSet<String> = sources()
        .iter()
        .filter(|(name, _)| name.starts_with("resources/js"))
        .flat_map(|(name, source)| texts_of(name, source))
        .collect();
    let shared: BTreeSet<String> = PAGE_TEXTS.iter().map(|&text| text.to_owned()).collect();

    assert_eq!(shown, shared, "update `PAGE_TEXTS` in src/lang.rs");
}

#[test]
fn no_part_has_a_fixed_english_text() {
    let found: Vec<String> = typescript_files("resources/js/components")
        .flat_map(|path| {
            let name = path.strip_prefix(ROOT).unwrap().display().to_string();

            fixed_part_texts(&name, &fs::read_to_string(path).unwrap())
        })
        .collect();

    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn the_part_check_finds_fixed_texts() {
    let wrong = r#"
        function PaginationPrevious({ text = "Previous" }) {}
        toast.add({ title: 'Loading' });
        <span className="sr-only">Toggle Sidebar</span>
        <SheetTitle>
            Sidebar
        </SheetTitle>
        <Button>{icon} Close</Button>
    "#;
    assert_eq!(fixed_part_texts("wrong.tsx", wrong).len(), 5);

    let right = r#"
        <span className="sr-only">{t('Close')}</span>
        <DialogClose data-slot="dialog-close" />
        export { Sidebar, SidebarTrigger, PaginationNext };
    "#;
    assert_eq!(fixed_part_texts("right.tsx", right), Vec::<String>::new());
}

#[test]
fn the_checks_find_wrong_calls_and_missing_translations() {
    let right = r#"lang::get!("Hello, :name", name = user.name); lang::choice!(2, ":count day", ":count days");"#;
    assert_eq!(problems("right.rs", right), Vec::<String>::new());
    assert_eq!(texts_of("right.rs", right), ["Hello, :name", ":count days"]);

    let wrong = r#"lang::get!(text); lang::get!("Hello, :name"); lang::get!("Hello", name = name);"#;
    assert_eq!(problems("wrong.rs", wrong).len(), 3);

    let right = r#"t('Hello, :name', { name: format(user, 'long') }); t("You're in")"#;
    assert_eq!(problems("right.tsx", right), Vec::<String>::new());

    let wrong = "t(text); t('Hello, :name'); t('Hello, :name', { name, extra: 1 })";
    assert_eq!(problems("wrong.tsx", wrong).len(), 3);

    let right = r#"{{ __("Hello, :name", name=first_name) }}"#;
    assert_eq!(problems("right.html", right), Vec::<String>::new());
    assert_eq!(problems("wrong.html", r#"{{ __("Hello, :name") }}"#).len(), 1);

    let fixed = r#"<Head title="Laravel" /><TextField label="Email" name="email" aria-label="Close" />"#;
    assert_eq!(fixed_attributes("fixed.tsx", fixed).len(), 3);

    let english = ["Hello, :name", "Close", "Save"].map(str::to_owned).into();
    let german = BTreeMap::from([
        ("Hello, :name".to_owned(), json!("Hallo, :vorname")),
        ("Close".to_owned(), json!("")),
    ]);
    assert_eq!(untranslated_texts(&english, &german).len(), 3);
}

/// Each source file that can show a text, by its path in the project. The two files that define the
/// functions for pages take any text.
fn sources() -> Vec<(String, String)> {
    ["src", "resources/js", "resources/views"]
        .into_iter()
        .flat_map(|directory| files(&Path::new(ROOT).join(directory)))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| ["rs", "ts", "tsx", "html"].iter().any(|known| extension == *known))
        })
        .map(|path| {
            let name = path.strip_prefix(ROOT).unwrap().display().to_string();

            (name, fs::read_to_string(&path).unwrap())
        })
        .filter(|(name, _)| !["src/lang.rs", "resources/js/lang.ts"].contains(&name.as_str()))
        .collect()
}

/// The English text of everything that the application itself shows.
fn app_texts() -> BTreeSet<String> {
    sources()
        .iter()
        .flat_map(|(name, source)| texts_of(name, source))
        .chain(codes::ALL.iter().map(|code| code.text().to_owned()))
        .chain([":currency :amount".to_owned()])
        .collect()
}

/// The translation functions of a kind of file, with the position of the text that is the key.
fn functions(file: &str) -> &'static [(&'static str, usize)] {
    match file.rsplit('.').next() {
        Some("rs") => &[("lang::get!", 0), ("lang::choice!", 2)],
        Some("html") => &[("__", 0), ("trans_choice", 2)],
        _ => &[("t", 0)],
    }
}

/// The texts that a file translates, and the subjects of its mailables.
fn texts_of(file: &str, source: &str) -> Vec<String> {
    let subjects = source
        .match_indices("#[mail(subject = \"")
        .filter_map(|(at, opening)| source[at + opening.len()..].split('"').next());

    functions(file)
        .iter()
        .flat_map(|&(function, key)| {
            calls(source, function)
                .into_iter()
                .filter_map(move |arguments| literal(arguments.get(key)?))
        })
        .chain(subjects)
        .map(str::to_owned)
        .collect()
}

/// Translation calls without a literal text, or with other parameters than the text has.
fn problems(file: &str, source: &str) -> Vec<String> {
    let mut found = Vec::new();

    for &(function, key) in functions(file) {
        for arguments in calls(source, function) {
            let Some(text) = arguments.get(key).and_then(|argument| literal(argument)) else {
                found.push(format!("{file}: `{function}` needs a literal text"));
                continue;
            };
            let passed: BTreeSet<&str> = arguments[key + 1..]
                .iter()
                .flat_map(|list| parameter_names(list))
                .collect();
            let mut expected = placeholders(text);

            // A plural function fills in the count itself.
            if key > 0 {
                expected.remove("count");
            }

            if passed != expected {
                found.push(format!(
                    "{file}: `{text}` has the parameters {expected:?}, but the call passes {passed:?}"
                ));
            }
        }
    }

    found
}

/// Texts that a language file does not translate, or translates with other placeholders.
fn untranslated_texts(english: &BTreeSet<String>, file: &BTreeMap<String, Value>) -> Vec<String> {
    let missing = english
        .iter()
        .filter(|text| !file.contains_key(*text))
        .map(|text| format!("`{text}` is missing"));
    let wrong = file.iter().flat_map(|(text, translation)| {
        let forms: Vec<&str> = match translation {
            Value::Object(forms) => forms.values().filter_map(Value::as_str).collect(),
            other => other.as_str().into_iter().collect(),
        };

        forms.into_iter().filter_map(move |form| {
            if form.is_empty() {
                return Some(format!("`{text}` is empty"));
            }

            // A plural form such as "one day" can leave a placeholder out.
            let (needed, used) = (placeholders(text), placeholders(form));
            let right = if translation.is_object() {
                used.is_subset(&needed)
            } else {
                used == needed
            };

            (!right).then(|| format!("`{text}` has other placeholders"))
        })
    });

    missing.chain(wrong).collect()
}

/// The `:name` placeholders of a text.
fn placeholders(text: &str) -> BTreeSet<&str> {
    text.split(':')
        .skip(1)
        .map(|after| {
            let end = after.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');

            &after[..end.unwrap_or(after.len())]
        })
        .filter(|name| name.starts_with(|c: char| c.is_ascii_lowercase()))
        .collect()
}

/// Attributes with fixed text for a user. The linter covers the text between tags.
fn fixed_attributes(file: &str, source: &str) -> Vec<String> {
    ["alt", "aria-label", "description", "label", "placeholder", "title"]
        .into_iter()
        .flat_map(|attribute| {
            let opening = format!(" {attribute}=\"");

            source
                .match_indices(&opening)
                .filter_map(|(at, _)| source[at + opening.len()..].split('"').next())
                .filter(|value| !value.is_empty())
                .map(move |value| format!("{file}: translate {attribute}=\"{value}\""))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The `.ts` and `.tsx` files under a folder of the project.
fn typescript_files(folder: &str) -> impl Iterator<Item = PathBuf> {
    files(&Path::new(ROOT).join(folder))
        .into_iter()
        .filter(|path| path.extension().is_some_and(|kind| kind == "ts" || kind == "tsx"))
}

/// Each text of a part that a source has as a whole string literal or as a whole JSX text, without
/// the ones that go through `t`.
fn fixed_part_texts(file: &str, source: &str) -> Vec<String> {
    PART_ENGLISH
        .into_iter()
        .filter(|text| {
            source.match_indices(text).any(|(at, _)| {
                let (before, after) = (&source[..at], &source[at + text.len()..]);
                let literal = ['"', '\'', '`'].into_iter().any(|quote| {
                    before
                        .strip_suffix(quote)
                        .is_some_and(|before| !before.trim_end().ends_with("t("))
                        && after.starts_with(quote)
                });
                // JSX text stands between a tag or an expression and the next one.
                let jsx_text = before.trim_end().ends_with(['>', '}']) && after.trim_start().starts_with(['<', '{']);

                literal || jsx_text
            })
        })
        .map(|text| format!("{file}: translate `{text}`"))
        .collect()
}

/// The arguments of each `function(...)` call.
fn calls<'a>(source: &'a str, function: &str) -> Vec<Vec<&'a str>> {
    let opening = format!("{function}(");

    source
        .match_indices(&opening)
        .filter(|(at, _)| !source[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
        .map(|(at, _)| list_items(&source[at + opening.len()..]))
        .collect()
}

/// Splits a list at its top-level commas, up to the bracket that closes it.
fn list_items(source: &str) -> Vec<&str> {
    let (mut depth, mut start, mut quote, mut escaped) = (0, 0, None, false);
    let mut items = Vec::new();

    for (at, c) in source.char_indices() {
        if let Some(open) = quote {
            if c == open && !escaped {
                quote = None;
            }

            escaped = c == '\\' && !escaped;
            continue;
        }

        match c {
            '\'' | '"' | '`' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => {
                items.push(&source[start..at]);
                break;
            }
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                items.push(&source[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }

    items
        .into_iter()
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect()
}

fn literal(argument: &str) -> Option<&str> {
    ['\'', '"']
        .into_iter()
        .find_map(|quote| argument.strip_prefix(quote)?.strip_suffix(quote))
}

/// The names in `{ a: 1, b }`, or in `a = 1`.
fn parameter_names(argument: &str) -> Vec<&str> {
    match argument.strip_prefix('{') {
        Some(list) => list_items(list)
            .into_iter()
            .map(|item| item.split(':').next().unwrap_or(item).trim())
            .collect(),
        None => vec![argument.split('=').next().unwrap_or(argument).trim()],
    }
}

fn files(directory: &Path) -> Vec<PathBuf> {
    fs::read_dir(directory)
        .unwrap()
        .flat_map(|entry| {
            let path = entry.unwrap().path();

            if path.is_dir() { files(&path) } else { vec![path] }
        })
        .collect()
}

/// The dashboard of the current team of the user.
async fn dashboard_of(user: &User) -> laravel::Result<String> {
    let user = User::find_or_fail(user.id).await?;
    let team_id = user
        .current_team_id
        .ok_or_else(|| laravel::Error::msg("the user has no current team"))?;

    Ok(format!("/teams/{team_id}/dashboard"))
}
