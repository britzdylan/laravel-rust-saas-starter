use app::events::auth::EmailChanged;
use app::http::handlers::{dashboard, email_changes, email_verifications};
use app::mail::{ConfirmEmailChange, EmailChangeRequested, VerifyYourEmail};
use app::models::User;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{event, mail};

const PASSWORD: &str = "Secret123";
const NEW_EMAIL: &str = "ada.new@example.com";

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .email("ada@example.com")
                .password(PASSWORD)
        })
        .create()
        .await
}

async fn log_in(app: &Application, email: &str, password: &str) -> TestResponse {
    app.post("/login")
        .form([("email", email), ("password", password)])
        .await
}

async fn request_change(app: &Application, user: &User, email: &str, current_password: &str) -> TestResponse {
    app.post("/settings/email")
        .acting_as(user)
        .from("/settings/email")
        .form([("email", email), ("current_password", current_password)])
        .await
}

async fn expect_credentials_refused(app: &Application, email: &str, password: &str) {
    log_in(app, email, password)
        .await
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "These credentials do not match our records.")])
        .assert_guest();
}

#[laravel::test]
async fn a_signed_in_user_sees_the_email_settings_page(app: Application) -> laravel::Result<()> {
    let user = ada().await?;

    app.get("/settings/email")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Email")
        .equals("pending_email", serde_json::Value::Null)
        .missing("auth.user.pending_email_token");

    Ok(())
}

#[laravel::test]
async fn users_can_request_an_email_change(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();

    let response = request_change(&app, &user, "Ada.New@Example.com", PASSWORD).await;

    response
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "We sent a confirmation link to your new email address.");

    let updated = User::find_or_fail(user.id).await?;
    assert_eq!(updated.email, "ada@example.com");
    assert_eq!(updated.pending_email.as_deref(), Some(NEW_EMAIL));
    assert!(updated.pending_email_token.is_some());

    let confirm_url = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();
    let raw_token = confirm_url.split('?').next().unwrap().rsplit('/').next().unwrap();
    let stored_token = updated.pending_email_token.as_deref().unwrap();
    assert_ne!(stored_token, raw_token);
    assert!(!stored_token.contains(raw_token));

    app.get("/settings/email")
        .acting_as(&updated)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Email")
        .equals("pending_email", NEW_EMAIL)
        .missing("auth.user.pending_email_token");

    mail.assert_queued_times::<ConfirmEmailChange>(1);
    mail.assert_queued_where::<ConfirmEmailChange>(|sent| {
        let escaped_url = sent.mailable().url.replace('&', "&amp;");
        sent.has_to(NEW_EMAIL)
            && sent.subject() == "Confirm your new email address"
            && sent.mailable().minutes == 120
            && sent
                .html()
                .is_some_and(|html| html.contains(&escaped_url) && html.contains("120"))
    });

    mail.assert_queued_times::<EmailChangeRequested>(1);
    mail.assert_queued_where::<EmailChangeRequested>(|sent| {
        sent.has_to("ada@example.com")
            && sent.subject() == "Email change requested"
            && sent.html().is_some_and(|html| html.contains(NEW_EMAIL))
    });

    log_in(&app, "ada@example.com", PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&user);

    expect_credentials_refused(&app, NEW_EMAIL, PASSWORD).await;

    Ok(())
}

#[laravel::test]
async fn requesting_the_current_email_is_refused(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();

    for email in ["ada@example.com", "ADA@example.com"] {
        request_change(&app, &user, email, PASSWORD)
            .await
            .assert_redirect_to("/settings/email")
            .assert_invalid(&["email"])
            .assert_invalid_messages(&[(
                "email",
                "The new email address must be different from your current email address.",
            )]);
    }

    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.email, "ada@example.com");
    assert!(unchanged.pending_email.is_none());
    assert!(unchanged.pending_email_token.is_none());
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn requesting_another_users_email_is_refused(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let _grace = User::factory()
        .state(|u, _| u.first_name("Grace").last_name("Hopper").email("grace@example.com"))
        .create()
        .await?;
    let mail = mail::fake();

    request_change(&app, &user, "grace@example.com", PASSWORD)
        .await
        .assert_redirect_to("/settings/email")
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "The email has already been taken.")]);

    let unchanged = User::find_or_fail(user.id).await?;
    assert!(unchanged.pending_email.is_none());
    assert!(unchanged.pending_email_token.is_none());
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_wrong_current_password_is_refused(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();

    let response = request_change(&app, &user, NEW_EMAIL, "Wrong12345").await;

    response
        .assert_redirect_to("/settings/email")
        .assert_invalid(&["current_password"])
        .assert_invalid_messages(&[("current_password", "The password is incorrect.")])
        .assert_session_missing_input("current_password");

    let unchanged = User::find_or_fail(user.id).await?;
    assert!(unchanged.pending_email.is_none());
    assert!(unchanged.pending_email_token.is_none());
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn an_invalid_email_is_refused(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();

    request_change(&app, &user, "not-an-email", PASSWORD)
        .await
        .assert_redirect_to("/settings/email")
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "The email field must be a valid email address.")]);

    let unchanged = User::find_or_fail(user.id).await?;
    assert!(unchanged.pending_email.is_none());
    assert!(unchanged.pending_email_token.is_none());
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn confirming_moves_the_email_verifies_it_and_dispatches_event(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = ada().await?;
    let old_verified_at = user.email_verified_at;
    let mail = mail::fake();
    let events = event::fake();

    request_change(&app, &user, NEW_EMAIL, PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let link = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();
    let pending_user = User::find_or_fail(user.id).await?;

    app.travel(5.minutes());

    app.get(&link)
        .acting_as(&pending_user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "Your email address has been changed.");

    let updated = User::find_or_fail(user.id).await?;
    assert_eq!(updated.email, NEW_EMAIL);
    assert!(updated.email_verified_at.is_some());
    assert!(updated.email_verified_at > old_verified_at);
    assert!(updated.pending_email.is_none());
    assert!(updated.pending_email_token.is_none());

    events.assert_dispatched_times::<EmailChanged>(1);
    events.assert_dispatched_where::<EmailChanged>(|event| {
        event.user_id == user.id && event.old_email == "ada@example.com" && event.new_email == NEW_EMAIL
    });

    log_in(&app, NEW_EMAIL, PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&updated);

    expect_credentials_refused(&app, "ada@example.com", PASSWORD).await;

    Ok(())
}

#[laravel::test]
async fn resending_issues_a_new_link_and_invalidates_the_old_one(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();
    let events = event::fake();

    request_change(&app, &user, NEW_EMAIL, PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let link_1 = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();
    let user = User::find_or_fail(user.id).await?;

    app.post("/settings/email/resend")
        .acting_as(&user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "We sent a new confirmation link to your new email address.");

    let queued = mail.queued::<ConfirmEmailChange>();
    assert_eq!(queued.len(), 2);
    let link_2 = queued[1].mailable().url.clone();
    assert!(queued[1].has_to(NEW_EMAIL));
    assert_ne!(link_1, link_2);
    let user = User::find_or_fail(user.id).await?;

    // The previous confirmation link no longer works.
    app.get(&link_1)
        .acting_as(&user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "That email change link has expired or is invalid. Please request a new one.",
        );

    let still_pending = User::find_or_fail(user.id).await?;
    assert_eq!(still_pending.email, "ada@example.com");
    assert_eq!(still_pending.pending_email.as_deref(), Some(NEW_EMAIL));
    events.assert_not_dispatched::<EmailChanged>();

    // The new confirmation link works.
    app.get(&link_2)
        .acting_as(&still_pending)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "Your email address has been changed.");

    assert_eq!(User::find_or_fail(user.id).await?.email, NEW_EMAIL);
    events.assert_dispatched_times::<EmailChanged>(1);

    Ok(())
}

#[laravel::test]
async fn cancelling_clears_pending_email_and_invalidates_the_link(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();
    let events = event::fake();

    request_change(&app, &user, NEW_EMAIL, PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let link = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();
    let user = User::find_or_fail(user.id).await?;

    app.delete("/settings/email")
        .acting_as(&user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "Your email change request has been cancelled.");

    let cancelled = User::find_or_fail(user.id).await?;
    assert_eq!(cancelled.email, "ada@example.com");
    assert!(cancelled.pending_email.is_none());
    assert!(cancelled.pending_email_token.is_none());

    app.get(&link)
        .acting_as(&cancelled)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "That email change link has expired or is invalid. Please request a new one.",
        );

    assert_eq!(User::find_or_fail(user.id).await?.email, "ada@example.com");
    events.assert_not_dispatched::<EmailChanged>();

    Ok(())
}

#[laravel::test]
async fn a_confirmation_link_works_only_once(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();
    let events = event::fake();

    request_change(&app, &user, NEW_EMAIL, PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let link = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();
    let pending = User::find_or_fail(user.id).await?;

    app.get(&link)
        .acting_as(&pending)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "Your email address has been changed.");

    let confirmed = User::find_or_fail(user.id).await?;
    app.get(&link)
        .acting_as(&confirmed)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "That email change link has expired or is invalid. Please request a new one.",
        );

    assert_eq!(User::find_or_fail(user.id).await?.email, NEW_EMAIL);
    events.assert_dispatched_times::<EmailChanged>(1);

    Ok(())
}

#[laravel::test]
async fn an_expired_confirmation_link_fails(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();
    let events = event::fake();

    request_change(&app, &user, NEW_EMAIL, PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let link = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();
    let pending = User::find_or_fail(user.id).await?;

    app.travel(2.hours());
    app.travel(1.second());

    app.get(&link)
        .acting_as(&pending)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "That email change link has expired or is invalid. Please request a new one.",
        );

    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.email, "ada@example.com");
    assert_eq!(unchanged.pending_email.as_deref(), Some(NEW_EMAIL));
    events.assert_not_dispatched::<EmailChanged>();

    Ok(())
}

#[laravel::test]
async fn a_newer_request_invalidates_the_previous_link(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let other_user = User::factory()
        .state(|u, _| u.email("grace@example.com").password(PASSWORD))
        .create()
        .await?;
    let mail = mail::fake();
    let events = event::fake();

    // Case 1: newer request to a different address.
    request_change(&app, &user, "ada.new@example.com", PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());
    let link_1 = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();

    request_change(&app, &user, "ada.other@example.com", PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());
    let link_2 = mail.queued::<ConfirmEmailChange>()[1].mailable().url.clone();
    let user = User::find_or_fail(user.id).await?;

    app.get(&link_1)
        .acting_as(&user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "That email change link has expired or is invalid. Please request a new one.",
        );
    assert_eq!(User::find_or_fail(user.id).await?.email, "ada@example.com");

    app.get(&link_2)
        .acting_as(&user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "Your email address has been changed.");
    assert_eq!(User::find_or_fail(user.id).await?.email, "ada.other@example.com");

    // Case 2: newer request to the same address.
    request_change(&app, &other_user, "grace.new@example.com", PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());
    let same_link_1 = mail.queued::<ConfirmEmailChange>()[2].mailable().url.clone();

    request_change(&app, &other_user, "grace.new@example.com", PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());
    let same_link_2 = mail.queued::<ConfirmEmailChange>()[3].mailable().url.clone();
    let other_user = User::find_or_fail(other_user.id).await?;

    app.get(&same_link_1)
        .acting_as(&other_user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "That email change link has expired or is invalid. Please request a new one.",
        );
    assert_eq!(User::find_or_fail(other_user.id).await?.email, "grace@example.com");

    app.get(&same_link_2)
        .acting_as(&other_user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "Your email address has been changed.");
    assert_eq!(User::find_or_fail(other_user.id).await?.email, "grace.new@example.com");

    events.assert_dispatched_times::<EmailChanged>(2);

    Ok(())
}

#[laravel::test]
async fn confirming_an_email_taken_after_request_fails(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();
    let events = event::fake();

    request_change(&app, &user, "taken@example.com", PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let link = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();
    let pending = User::find_or_fail(user.id).await?;

    User::factory()
        .state(|u, _| u.email("taken@example.com"))
        .create()
        .await?;

    app.get(&link)
        .acting_as(&pending)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "That email address is already taken. Please request a different one.",
        );

    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.email, "ada@example.com");
    assert!(unchanged.pending_email.is_none());
    assert!(unchanged.pending_email_token.is_none());
    events.assert_not_dispatched::<EmailChanged>();

    Ok(())
}

#[laravel::test]
async fn another_user_cannot_confirm_the_link(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = User::factory()
        .state(|u, _| u.first_name("Grace").last_name("Hopper").email("grace@example.com"))
        .create()
        .await?;
    let mail = mail::fake();
    let events = event::fake();

    request_change(&app, &ada, NEW_EMAIL, PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let link = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();

    app.get(&link)
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "That email change link has expired or is invalid. Please request a new one.",
        );

    assert_eq!(User::find_or_fail(ada.id).await?.email, "ada@example.com");
    assert_eq!(User::find_or_fail(grace.id).await?.email, "grace@example.com");
    events.assert_not_dispatched::<EmailChanged>();

    Ok(())
}

#[laravel::test]
async fn email_change_and_signup_verification_links_are_not_interchangeable(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let unverified = User::factory().unverified().create().await?;
    let mail = mail::fake();
    let events = event::fake();

    request_change(&app, &ada, NEW_EMAIL, PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());
    let change_link = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();

    app.post("/verify-email").acting_as(&unverified).await.assert_redirect();
    let verify_link = mail.queued::<VerifyYourEmail>()[0].mailable().url.clone();

    // Email change link rewritten to sign-up verification handler is rejected.
    let rewritten_to_verify = change_link.replace("/settings/email/confirm/", "/verify-email/");
    app.get(&rewritten_to_verify)
        .acting_as(&unverified)
        .await
        .assert_redirect_to_route(email_verifications::create, ());
    assert!(User::find_or_fail(unverified.id).await?.email_verified_at.is_none());
    assert_eq!(User::find_or_fail(ada.id).await?.email, "ada@example.com");

    // Verify the unverified user first so it can reach the email change confirmation route.
    app.get(&verify_link).acting_as(&unverified).await.assert_redirect();
    let now_verified = User::find_or_fail(unverified.id).await?;
    assert!(now_verified.email_verified_at.is_some());

    // Sign-up verification link rewritten to email change handler is rejected.
    let rewritten_to_change = verify_link.replace("/verify-email/", "/settings/email/confirm/");
    app.get(&rewritten_to_change)
        .acting_as(&now_verified)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has(
            "status",
            "That email change link has expired or is invalid. Please request a new one.",
        );
    assert_eq!(User::find_or_fail(now_verified.id).await?.email, unverified.email);
    events.assert_not_dispatched::<EmailChanged>();

    Ok(())
}

#[laravel::test]
async fn guests_are_redirected_to_login_from_confirmation_link(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();

    request_change(&app, &user, NEW_EMAIL, PASSWORD)
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let link = mail.queued::<ConfirmEmailChange>()[0].mailable().url.clone();

    app.get(&link).await.assert_redirect_to("/login");

    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.email, "ada@example.com");
    assert_eq!(unchanged.pending_email.as_deref(), Some(NEW_EMAIL));

    Ok(())
}

#[laravel::test]
async fn resend_and_cancel_without_pending_email_do_nothing(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();

    app.post("/settings/email/resend")
        .acting_as(&user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_missing("status");

    app.delete("/settings/email")
        .acting_as(&user)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_missing("status");

    mail.assert_nothing_sent();
    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.email, "ada@example.com");
    assert!(unchanged.pending_email.is_none());
    assert!(unchanged.pending_email_token.is_none());

    Ok(())
}
