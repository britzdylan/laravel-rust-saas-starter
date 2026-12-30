use app::http::handlers::{dashboard, passwords};
use app::mail::PasswordChanged;
use app::models::User;
use laravel::mail;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const OLD_PASSWORD: &str = "Secret123";
const NEW_PASSWORD: &str = "Changed456";

fn change<'a>(current: &'a str, password: &'a str, confirmation: &'a str) -> [(&'static str, &'a str); 3] {
    [
        ("current_password", current),
        ("password", password),
        ("password_confirmation", confirmation),
    ]
}

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").password(OLD_PASSWORD))
        .create()
        .await
}

async fn log_in(app: &Application, user: &User, password: &str) -> TestResponse {
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", password)])
        .await
}

async fn expect_password_unchanged(app: &Application, user: &User) -> laravel::Result<()> {
    log_in(app, user, OLD_PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(user);

    log_in(app, user, NEW_PASSWORD)
        .await
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "These credentials do not match our records.")])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_signed_in_user_sees_the_password_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/password")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Password");

    Ok(())
}

#[laravel::test]
async fn users_can_change_their_password(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();
    let session = log_in(&app, &user, OLD_PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    let response = app
        .post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .form(change(OLD_PASSWORD, NEW_PASSWORD, NEW_PASSWORD))
        .await;

    response
        .assert_redirect_to_route(passwords::edit, ())
        .assert_session_has("status", "Your password has been changed.")
        .assert_authenticated_as(&user);

    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&response)
        .await
        .assert_ok();

    mail.assert_queued_times::<PasswordChanged>(1);
    mail.assert_queued_to::<PasswordChanged>(&user);
    mail.assert_queued_where::<PasswordChanged>(|sent| {
        sent.has_to(&user.email)
            && sent.subject() == "Your password was changed"
            && sent
                .html()
                .is_some_and(|html| html.contains("Your password was changed") && html.contains("Hi Ada,"))
    });

    log_in(&app, &user, OLD_PASSWORD)
        .await
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "These credentials do not match our records.")])
        .assert_guest();

    log_in(&app, &user, NEW_PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn changing_the_password_signs_out_other_sessions(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let _mail = mail::fake();

    let second_session = log_in(&app, &user, OLD_PASSWORD).await;
    second_session.assert_redirect_to_route(dashboard::show, ());

    let first_session = log_in(&app, &user, OLD_PASSWORD).await;
    first_session.assert_authenticated_as(&user);

    let response = app
        .post("/settings/password")
        .with_cookies_from(&first_session)
        .from("/settings/password")
        .form(change(OLD_PASSWORD, NEW_PASSWORD, NEW_PASSWORD))
        .await;

    response.assert_redirect_to_route(passwords::edit, ());

    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&response)
        .await
        .assert_ok();
    app.get("/dashboard")
        .with_cookies_from(&second_session)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn a_wrong_current_password_changes_nothing(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();

    let second_session = log_in(&app, &user, OLD_PASSWORD).await;
    let session = log_in(&app, &user, OLD_PASSWORD).await;

    let response = app
        .post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .form(change("Wrong12345", NEW_PASSWORD, NEW_PASSWORD))
        .await;

    response
        .assert_redirect_to("/settings/password")
        .assert_invalid(&["current_password"])
        .assert_valid(&["password", "password_confirmation"])
        .assert_invalid_messages(&[("current_password", "The password is incorrect.")])
        .assert_authenticated_as(&user);

    for field in ["current_password", "password", "password_confirmation"] {
        response.assert_session_missing_input(field);
    }

    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&response)
        .await
        .assert_ok();
    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&second_session)
        .await
        .assert_ok();
    mail.assert_nothing_sent();

    expect_password_unchanged(&app, &user).await?;

    Ok(())
}

#[laravel::test]
async fn a_mismatched_confirmation_changes_nothing(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();
    let session = log_in(&app, &user, OLD_PASSWORD).await;

    let response = app
        .post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .form(change(OLD_PASSWORD, NEW_PASSWORD, "Changed457"))
        .await;

    response
        .assert_redirect_to("/settings/password")
        .assert_invalid(&["password"])
        .assert_valid(&["current_password", "password_confirmation"])
        .assert_invalid_messages(&[("password", "The password field confirmation does not match.")])
        .assert_authenticated_as(&user);

    for field in ["current_password", "password", "password_confirmation"] {
        response.assert_session_missing_input(field);
    }

    mail.assert_nothing_sent();
    expect_password_unchanged(&app, &user).await?;

    Ok(())
}

#[laravel::test]
async fn a_weak_new_password_changes_nothing(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let mail = mail::fake();
    let session = log_in(&app, &user, OLD_PASSWORD).await;

    let response = app
        .post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .form(change(OLD_PASSWORD, "Secretabc", "Secretabc"))
        .await;

    response
        .assert_redirect_to("/settings/password")
        .assert_invalid(&["password"])
        .assert_valid(&["current_password", "password_confirmation"])
        .assert_invalid_messages(&[("password", "The password field must contain at least one number.")])
        .assert_authenticated_as(&user);

    for field in ["current_password", "password", "password_confirmation"] {
        response.assert_session_missing_input(field);
    }

    mail.assert_nothing_sent();
    expect_password_unchanged(&app, &user).await?;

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
