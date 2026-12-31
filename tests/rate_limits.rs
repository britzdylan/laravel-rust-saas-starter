use app::mail::{ConfirmEmailChange, ResetYourPassword, VerifyYourEmail};
use app::models::User;
use laravel::http::client::Attachment;
use laravel::rate_limit::TooManyAttempts;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{mail, storage};

/// Each request comes from its own client, so that only the limit under test can refuse it.
fn client(number: u8) -> [u8; 4] {
    [203, 0, 113, number]
}

/// Ask for a reset link on the web route for an odd client, and on the API route for an even one.
async fn forgot_password(app: &Application, email: &str, number: u8) -> TestResponse {
    if number % 2 == 1 {
        app.post("/forgot-password")
            .with_ip(client(number))
            .form([("email", email)])
            .await
    } else {
        app.post("/api/auth/forgot-password")
            .with_ip(client(number))
            .json(json!({ "email": email }))
            .await
    }
}

fn registration(email: &str) -> serde_json::Value {
    json!({
        "first_name": "Ada",
        "last_name": "Lovelace",
        "email": email,
        "password": "Secret123",
        "password_confirmation": "Secret123",
    })
}

async fn wrong_password_web(app: &Application, email: &str) -> TestResponse {
    app.post("/login").form([("email", email), ("password", "wrong")]).await
}

async fn wrong_password_api(app: &Application, email: &str) -> TestResponse {
    app.post("/api/auth/login")
        .json(json!({ "email": email, "password": "wrong" }))
        .await
}

#[laravel::test]
async fn the_fourth_email_for_an_address_is_refused_from_any_client(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let user = User::factory().create().await?;

    for number in 1..=3 {
        assert!(forgot_password(&app, &user.email, number).await.status().as_u16() < 400);
    }

    for number in 4..=5 {
        forgot_password(&app, &user.email, number)
            .await
            .assert_status(429)
            .assert_error::<TooManyAttempts>();
    }

    let refused = forgot_password(&app, &user.email.to_uppercase(), 6).await;
    refused.assert_status(429);
    assert!(refused.header("retry-after").is_some());

    // Another address has its own count.
    forgot_password(&app, "other@example.com", 7).await.assert_redirect();

    Ok(())
}

#[laravel::test]
async fn known_and_unknown_addresses_get_the_same_answers(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let user = User::factory().create().await?;
    let answers = async |email: &str, first_client: u8| {
        let mut answers = Vec::new();

        for number in 0..4 {
            let response = app
                .post("/api/auth/forgot-password")
                .with_ip(client(first_client + number))
                .json(json!({ "email": email }))
                .await;
            answers.push((response.status().as_u16(), response.json()));
        }

        answers
    };

    let known = answers(&user.email, 0).await;
    let unknown = answers("nobody@example.com", 10).await;

    assert_eq!(known, unknown);
    assert_eq!(
        known.iter().map(|(status, _)| *status).collect::<Vec<_>>(),
        [200, 200, 200, 429]
    );

    Ok(())
}

#[laravel::test]
async fn the_email_limit_resets_with_time(app: Application) {
    let _mail = mail::fake();

    for number in 1..=3 {
        forgot_password(&app, "ada@example.com", number * 2).await.assert_ok();
    }

    // Not 5 minutes after, although the limit is 3 in 15 minutes.
    app.travel(14.minutes());
    forgot_password(&app, "ada@example.com", 2).await.assert_status(429);

    app.travel(1.minute());
    forgot_password(&app, "ada@example.com", 2).await.assert_ok();
    forgot_password(&app, "ada@example.com", 2).await.assert_status(429);

    app.travel(45.minutes());
    for _ in 0..3 {
        forgot_password(&app, "ada@example.com", 2).await.assert_ok();
    }
    forgot_password(&app, "ada@example.com", 2).await.assert_status(429);
}

#[laravel::test]
async fn every_email_to_an_address_counts(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.post("/api/auth/register")
        .json(registration("ada@example.com"))
        .await
        .assert_created();
    let user = User::query()
        .filter(User::email.eq("ada@example.com"))
        .first_or_fail()
        .await?;

    app.post("/verify-email").acting_as(&user).await.assert_redirect();
    forgot_password(&app, &user.email, 2).await.assert_ok();

    app.post("/api/auth/email/verification-notification")
        .acting_as(&user)
        .await
        .assert_status(429);
    app.post("/verify-email").acting_as(&user).await.assert_status(429);
    forgot_password(&app, &user.email, 3).await.assert_status(429);

    assert_eq!(mail.queued::<VerifyYourEmail>().len(), 2);
    assert_eq!(mail.queued::<ResetYourPassword>().len(), 1);

    Ok(())
}

#[laravel::test]
async fn a_refused_registration_makes_no_account(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();

    for number in 1..=3 {
        forgot_password(&app, "ada@example.com", number).await;
    }

    app.post("/register")
        .form([
            ("first_name", "Ada"),
            ("last_name", "Lovelace"),
            ("email", "ada@example.com"),
            ("password", "Secret123"),
            ("password_confirmation", "Secret123"),
        ])
        .await
        .assert_status(429)
        .assert_guest();
    app.post("/api/auth/register")
        .json(registration("ada@example.com"))
        .await
        .assert_status(429)
        .assert_guest();

    assert_eq!(User::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn web_and_api_sign_ins_share_the_attempts_of_an_address(app: Application) -> laravel::Result<()> {
    // The web route turns letters such as `é` into ASCII for its count.
    for email in ["ada@example.com", "rené@example.com"] {
        for _ in 0..5 {
            wrong_password_web(&app, email).await;
        }

        wrong_password_api(&app, email).await.assert_status(429);
    }

    for _ in 0..5 {
        wrong_password_api(&app, "bo@example.com").await.assert_status(401);
    }
    wrong_password_web(&app, "bo@example.com")
        .await
        .assert_invalid_messages(&[("email", "Too many login attempts.")]);

    Ok(())
}

#[laravel::test]
async fn one_client_cannot_try_many_addresses(app: Application) {
    for number in 0..10 {
        wrong_password_web(&app, &format!("web{number}@example.com"))
            .await
            .assert_redirect();
        wrong_password_api(&app, &format!("api{number}@example.com"))
            .await
            .assert_status(401);
    }

    wrong_password_web(&app, "one-more@example.com")
        .await
        .assert_status(429);
    wrong_password_api(&app, "one-more@example.com")
        .await
        .assert_status(429);

    app.post("/api/auth/login")
        .with_ip(client(1))
        .json(json!({ "email": "one-more@example.com", "password": "wrong" }))
        .await
        .assert_status(401);
}

#[laravel::test]
async fn web_and_api_routes_share_their_limits(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let verified = User::factory().create().await?;

    for number in 0..3 {
        app.post("/forgot-password")
            .form([("email", format!("web{number}@example.com").as_str())])
            .await
            .assert_redirect();
        app.post("/api/auth/forgot-password")
            .json(json!({ "email": format!("api{number}@example.com") }))
            .await
            .assert_ok();

        app.get("/reset-password/x?email=ada@example.com").await.assert_ok();
        app.get("/api/auth/reset-password/x?email=ada@example.com")
            .await
            .assert_bad_request();

        app.post("/reset-password")
            .form([("email", "")])
            .await
            .assert_redirect();
        app.post("/api/auth/reset-password")
            .json(json!({}))
            .await
            .assert_status(422);

        app.post("/verify-email").acting_as(&verified).await.assert_redirect();
        app.post("/api/auth/email/verification-notification")
            .acting_as(&verified)
            .await
            .assert_ok();
    }

    app.post("/forgot-password")
        .form([("email", "ada@example.com")])
        .await
        .assert_status(429);
    app.get("/reset-password/x?email=ada@example.com")
        .await
        .assert_status(429);
    app.post("/reset-password")
        .form([("email", "")])
        .await
        .assert_status(429);
    app.post("/verify-email").acting_as(&verified).await.assert_status(429);

    for number in 0..6 {
        app.post("/api/auth/register")
            .with_ip(client(9))
            .json(registration(&format!("new{number}@example.com")))
            .await
            .assert_created();
    }
    app.post("/register")
        .with_ip(client(9))
        .form([("email", "new@example.com")])
        .await
        .assert_status(429);

    Ok(())
}

#[laravel::test]
async fn each_signed_in_user_has_a_limit(app: Application) -> laravel::Result<()> {
    // The limit refills bit by bit as time passes, so the burst must not cross a refill.
    app.freeze_time();

    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    let dashboard = dashboard_of(&user).await?;

    for _ in 0..60 {
        app.get(&dashboard).acting_as(&user).await.assert_ok();
        app.get("/api/auth/me").acting_as(&user).await.assert_ok();
    }

    app.get(&dashboard).acting_as(&user).await.assert_status(429);
    app.get("/api/auth/me")
        .with_ip(client(1))
        .acting_as(&user)
        .await
        .assert_status(429);
    app.get("/api/auth/me").acting_as(&other).await.assert_ok();

    app.travel(1.minute());
    app.get(&dashboard).acting_as(&user).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn password_changes_are_limited_for_each_user(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory()
        .state(|user, _| user.password("Secret123"))
        .create()
        .await?;
    let other = User::factory()
        .state(|user, _| user.password("Secret123"))
        .create()
        .await?;

    let session = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "Secret123")])
        .await;
    session.assert_redirect();

    for _ in 0..6 {
        app.post("/settings/password")
            .with_cookies_from(&session)
            .from("/settings/password")
            .form([
                ("current_password", "Wrong12345"),
                ("password", "Changed456"),
                ("password_confirmation", "Changed456"),
            ])
            .await
            .assert_redirect();
    }

    let refused = app
        .post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .form([
            ("current_password", "Secret123"),
            ("password", "Changed456"),
            ("password_confirmation", "Changed456"),
        ])
        .await;
    refused.assert_status(429);
    assert!(refused.header("retry-after").is_some());

    mail.assert_nothing_sent();
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "Secret123")])
        .await
        .assert_redirect()
        .assert_authenticated_as(&user);

    let other_session = app
        .post("/login")
        .form([("email", other.email.as_str()), ("password", "Secret123")])
        .await;
    app.post("/settings/password")
        .with_cookies_from(&other_session)
        .from("/settings/password")
        .form([
            ("current_password", "Secret123"),
            ("password", "Changed456"),
            ("password_confirmation", "Changed456"),
        ])
        .await
        .assert_redirect()
        .assert_session_has("status", "Your password has been changed.");

    app.travel(1.minute());
    app.post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .form([
            ("current_password", "Secret123"),
            ("password", "Changed456"),
            ("password_confirmation", "Changed456"),
        ])
        .await
        .assert_redirect_to("/settings/password")
        .assert_session_has("status", "Your password has been changed.");

    Ok(())
}

#[laravel::test]
async fn account_deletions_are_limited_for_each_user(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory()
        .state(|user, _| user.password("Secret123"))
        .create()
        .await?;
    let other = User::factory()
        .state(|user, _| user.password("Secret123"))
        .create()
        .await?;

    let session = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "Secret123")])
        .await;
    session.assert_redirect();

    for _ in 0..6 {
        app.post("/settings/delete-account")
            .with_cookies_from(&session)
            .from("/settings/delete-account")
            .form([("current_password", "Wrong12345")])
            .await
            .assert_redirect();
    }

    let refused = app
        .post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", "Secret123")])
        .await;
    refused.assert_status(429);
    assert!(refused.header("retry-after").is_some());

    User::find_or_fail(user.id).await?;
    mail.assert_nothing_sent();

    let other_session = app
        .post("/login")
        .form([("email", other.email.as_str()), ("password", "Secret123")])
        .await;
    app.post("/settings/delete-account")
        .with_cookies_from(&other_session)
        .from("/settings/delete-account")
        .form([("current_password", "Secret123")])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.");

    app.travel(1.minute());
    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", "Secret123")])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.");

    Ok(())
}

#[laravel::test]
async fn email_changes_are_limited_for_each_user(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory()
        .state(|user, _| user.password("Secret123"))
        .create()
        .await?;
    let other = User::factory()
        .state(|user, _| user.password("Secret123"))
        .create()
        .await?;

    let session = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "Secret123")])
        .await;
    session.assert_redirect();

    for _ in 0..6 {
        app.post("/settings/email")
            .with_cookies_from(&session)
            .from("/settings/email")
            .form([("email", "ada.new@example.com"), ("current_password", "Wrong12345")])
            .await
            .assert_redirect();
    }

    let refused = app
        .post("/settings/email")
        .with_cookies_from(&session)
        .from("/settings/email")
        .form([("email", "ada.new@example.com"), ("current_password", "Secret123")])
        .await;
    refused.assert_status(429);
    assert!(refused.header("retry-after").is_some());

    assert!(User::find_or_fail(user.id).await?.pending_email.is_none());
    mail.assert_nothing_sent();

    let other_session = app
        .post("/login")
        .form([("email", other.email.as_str()), ("password", "Secret123")])
        .await;
    app.post("/settings/email")
        .with_cookies_from(&other_session)
        .from("/settings/email")
        .form([("email", "other.new@example.com"), ("current_password", "Secret123")])
        .await
        .assert_redirect_to("/settings/email")
        .assert_session_has("status", "We sent a confirmation link to your new email address.");

    app.travel(1.minute());
    app.post("/settings/email")
        .with_cookies_from(&session)
        .from("/settings/email")
        .form([("email", "ada.new@example.com"), ("current_password", "Secret123")])
        .await
        .assert_redirect_to("/settings/email")
        .assert_session_has("status", "We sent a confirmation link to your new email address.");

    Ok(())
}

#[laravel::test]
async fn email_change_resends_are_limited_for_each_user(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    for _ in 0..6 {
        app.post("/settings/email/resend")
            .acting_as(&user)
            .await
            .assert_redirect_to("/settings/email");
    }

    let refused = app.post("/settings/email/resend").acting_as(&user).await;
    refused.assert_status(429);
    assert!(refused.header("retry-after").is_some());

    app.post("/settings/email/resend")
        .acting_as(&other)
        .await
        .assert_redirect_to("/settings/email");

    app.travel(1.minute());
    app.post("/settings/email/resend")
        .acting_as(&user)
        .await
        .assert_redirect_to("/settings/email");

    Ok(())
}

#[laravel::test]
async fn email_change_confirms_are_limited_for_each_user(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let path = format!("/settings/email/confirm/{}/not-a-token", user.id);

    for _ in 0..6 {
        app.get(&path)
            .acting_as(&user)
            .await
            .assert_redirect_to("/settings/email");
    }

    let refused = app.get(&path).acting_as(&user).await;
    refused.assert_status(429);
    assert!(refused.header("retry-after").is_some());

    app.get(&path)
        .acting_as(&other)
        .await
        .assert_redirect_to("/settings/email");

    app.travel(1.minute());
    app.get(&path)
        .acting_as(&user)
        .await
        .assert_redirect_to("/settings/email");

    Ok(())
}

#[laravel::test]
async fn email_change_requests_and_resends_share_the_email_to_limit(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().state(|u, _| u.password("Secret123")).create().await?;
    let other = User::factory().state(|u, _| u.password("Secret123")).create().await?;

    app.post("/settings/email")
        .acting_as(&user)
        .from("/settings/email")
        .form([("email", "target@example.com"), ("current_password", "Secret123")])
        .await
        .assert_redirect_to("/settings/email")
        .assert_session_has("status", "We sent a confirmation link to your new email address.");

    let pending = User::find_or_fail(user.id).await?;
    for _ in 0..2 {
        app.post("/settings/email/resend")
            .acting_as(&pending)
            .await
            .assert_redirect_to("/settings/email")
            .assert_session_has("status", "We sent a new confirmation link to your new email address.");
    }

    let refused_resend = app.post("/settings/email/resend").acting_as(&pending).await;
    refused_resend.assert_status(429);
    assert!(refused_resend.header("retry-after").is_some());

    let refused_request = app
        .post("/settings/email")
        .acting_as(&other)
        .from("/settings/email")
        .form([("email", "TARGET@example.com"), ("current_password", "Secret123")])
        .await;
    refused_request.assert_status(429);
    assert!(refused_request.header("retry-after").is_some());

    forgot_password(&app, "target@example.com", 4).await.assert_status(429);

    assert_eq!(mail.queued::<ConfirmEmailChange>().len(), 3);
    assert!(User::find_or_fail(other.id).await?.pending_email.is_none());

    Ok(())
}

#[laravel::test]
async fn avatar_updates_are_limited_for_each_user(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    // 10 requests alternating upload and remove, ending with an avatar stored on disk.
    for step in 0..10 {
        if step % 2 == 0 {
            app.post("/settings/profile/avatar")
                .acting_as(&user)
                .from("/settings/profile")
                .attach("avatar", Attachment::fake_image("photo.png", 16, 16))
                .await
                .assert_redirect_to("/settings/profile");
        } else if step < 9 {
            app.delete("/settings/profile/avatar")
                .acting_as(&user)
                .from("/settings/profile")
                .await
                .assert_redirect_to("/settings/profile");
        } else {
            app.post("/settings/profile/avatar")
                .acting_as(&user)
                .from("/settings/profile")
                .attach("avatar", Attachment::fake_image("last.png", 16, 16))
                .await
                .assert_redirect_to("/settings/profile");
        }
    }

    let kept_path = User::find_or_fail(user.id)
        .await?
        .avatar_path
        .expect("avatar_path should be set");
    disk.assert_exists(&kept_path).await;

    let refused_delete = app
        .delete("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .await;
    refused_delete.assert_status(429);
    assert!(refused_delete.header("retry-after").is_some());

    let refused_upload = app
        .post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::fake_image("blocked.png", 16, 16))
        .await;
    refused_upload.assert_status(429);
    assert!(refused_upload.header("retry-after").is_some());

    assert_eq!(
        User::find_or_fail(user.id).await?.avatar_path.as_deref(),
        Some(kept_path.as_str())
    );
    disk.assert_exists(&kept_path).await;

    // Another signed-in user is not affected.
    app.post("/settings/profile/avatar")
        .acting_as(&other)
        .from("/settings/profile")
        .attach("avatar", Attachment::fake_image("other.png", 16, 16))
        .await
        .assert_redirect_to("/settings/profile")
        .assert_session_has("status", "Your avatar has been updated.");

    // After one minute, requests succeed again.
    app.travel(1.minute());
    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::fake_image("again.png", 16, 16))
        .await
        .assert_redirect_to("/settings/profile")
        .assert_session_has("status", "Your avatar has been updated.");

    Ok(())
}

/// The dashboard of the current team of the user.
async fn dashboard_of(user: &User) -> laravel::Result<String> {
    let user = User::find_or_fail(user.id).await?;
    let team_id = user
        .current_team_id
        .ok_or_else(|| laravel::Error::msg("the user has no current team"))?;

    Ok(format!("/teams/{team_id}/dashboard"))
}
