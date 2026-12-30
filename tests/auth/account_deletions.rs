use std::sync::{Arc, Mutex};

use app::actions::account_deletion::{ClosureStep, ClosureSteps};
use app::http::handlers::{account_deletions, dashboard};
use app::mail::AccountDeleted;
use app::models::User;
use laravel::db::{self, col};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{mail, storage};

const PASSWORD: &str = "Secret123";

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").password(PASSWORD))
        .create()
        .await
}

async fn log_in(app: &Application, user: &User, password: &str) -> TestResponse {
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", password)])
        .await
}

async fn insert_session(user_id: u64, id: &str) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO sessions (id, user_id, payload, last_activity) VALUES ({id}, {user_id}, '', CURRENT_TIMESTAMP)"
    )
    .insert()
    .await?;

    Ok(())
}

async fn insert_token(user_id: u64, name: &str) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO personal_access_tokens (user_id, name, token, scopes, created_at) VALUES ({user_id}, {name}, 'token', '[]', CURRENT_TIMESTAMP)"
    )
    .insert()
    .await?;

    Ok(())
}

async fn count_rows(table: &str, user_id: u64) -> laravel::Result<u64> {
    db::table(table).filter(col("user_id").eq(user_id)).count().await
}

fn avatar(user_id: u64) -> String {
    format!("users/{user_id}/avatar.png")
}

#[laravel::test]
async fn a_signed_in_user_sees_the_delete_account_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/delete-account")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/DeleteAccount");

    Ok(())
}

#[laravel::test]
async fn users_can_delete_their_account(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;
    let other = User::factory()
        .state(|user, _| user.password(PASSWORD))
        .create()
        .await?;

    disk.put(&avatar(user.id), "avatar").await?;
    disk.put(&avatar(other.id), "other avatar").await?;
    insert_session(user.id, "session-of-ada").await?;
    insert_token(user.id, "ada-token").await?;
    insert_session(other.id, "session-of-other").await?;
    insert_token(other.id, "other-token").await?;

    let mail = mail::fake();
    let session = log_in(&app, &user, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());
    let second_session = log_in(&app, &user, PASSWORD).await;
    second_session.assert_redirect_to_route(dashboard::show, ());

    let email = user.email.clone();
    let response = app
        .post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await;

    response
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.")
        .assert_guest();
    app.get("/dashboard").with_cookies_from(&response).await.assert_guest();
    app.get("/dashboard")
        .with_cookies_from(&second_session)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    assert!(User::find_or_fail(user.id).await.is_err());
    assert_eq!(count_rows("sessions", user.id).await?, 0);
    assert_eq!(count_rows("personal_access_tokens", user.id).await?, 0);
    disk.assert_missing(&avatar(user.id)).await;

    User::find_or_fail(other.id).await?;
    assert_eq!(count_rows("sessions", other.id).await?, 1);
    assert_eq!(count_rows("personal_access_tokens", other.id).await?, 1);
    disk.assert_exists(&avatar(other.id)).await;

    mail.assert_queued_times::<AccountDeleted>(1);
    mail.assert_queued_where::<AccountDeleted>(|sent| {
        sent.has_to(&email)
            && sent.subject() == "Your account has been deleted"
            && sent.html().is_some_and(|html| {
                html.contains("Hi Ada,") && html.contains("All of your data and active sessions have been removed.")
            })
    });

    log_in(&app, &user, PASSWORD)
        .await
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "These credentials do not match our records.")])
        .assert_guest();
    log_in(&app, &other, PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&other);

    Ok(())
}

#[laravel::test]
async fn a_failed_closure_step_keeps_the_account(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    disk.put(&avatar(user.id), "avatar").await?;
    insert_session(user.id, "session-of-ada").await?;
    insert_token(user.id, "ada-token").await?;

    let ran = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let first: ClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push("first");
                // This write must roll back with the transaction when a later step fails.
                db::query!("DELETE FROM personal_access_tokens WHERE user_id = {context.user_id}")
                    .delete()
                    .await?;
                Ok(())
            })
        })
    };
    let failing: ClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |_context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push("second");
                Err(laravel::Error::msg("closure step failed"))
            })
        })
    };
    let third: ClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |_context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push("third");
                Ok(())
            })
        })
    };
    app.swap(ClosureSteps(vec![
        ("first", first),
        ("second", failing),
        ("third", third),
    ]));

    let mail = mail::fake();
    let session = log_in(&app, &user, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to_route(account_deletions::edit, ())
        .assert_session_has("status", "We couldn't delete your account. Please try again.")
        .assert_authenticated_as(&user);

    assert_eq!(*ran.lock().unwrap(), ["first", "second"]);
    User::find_or_fail(user.id).await?;
    assert_eq!(count_rows("sessions", user.id).await?, 1);
    assert_eq!(count_rows("personal_access_tokens", user.id).await?, 1);
    disk.assert_exists(&avatar(user.id)).await;
    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&session)
        .await
        .assert_ok();
    mail.assert_nothing_sent();

    log_in(&app, &user, PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_deletes_nothing(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    disk.put(&avatar(user.id), "avatar").await?;
    insert_session(user.id, "session-of-ada").await?;
    insert_token(user.id, "ada-token").await?;

    let mail = mail::fake();
    let second_session = log_in(&app, &user, PASSWORD).await;
    let session = log_in(&app, &user, PASSWORD).await;

    let response = app
        .post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", "Wrong12345")])
        .await;

    response
        .assert_redirect_to("/settings/delete-account")
        .assert_invalid(&["current_password"])
        .assert_invalid_messages(&[("current_password", "The password is incorrect.")])
        .assert_authenticated_as(&user);
    response.assert_session_missing_input("current_password");

    User::find_or_fail(user.id).await?;
    assert_eq!(count_rows("sessions", user.id).await?, 1);
    assert_eq!(count_rows("personal_access_tokens", user.id).await?, 1);
    disk.assert_exists(&avatar(user.id)).await;
    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&response)
        .await
        .assert_ok();
    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&second_session)
        .await
        .assert_ok();
    mail.assert_nothing_sent();

    log_in(&app, &user, PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn an_empty_password_deletes_nothing(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    disk.put(&avatar(user.id), "avatar").await?;
    insert_session(user.id, "session-of-ada").await?;
    insert_token(user.id, "ada-token").await?;

    let mail = mail::fake();
    let session = log_in(&app, &user, PASSWORD).await;

    let forms: [&[(&str, &str)]; 2] = [&[("current_password", "")], &[]];

    for form in forms {
        app.post("/settings/delete-account")
            .with_cookies_from(&session)
            .from("/settings/delete-account")
            .form(form.to_vec())
            .await
            .assert_redirect_to("/settings/delete-account")
            .assert_invalid(&["current_password"])
            .assert_invalid_messages(&[("current_password", "The current password field is required.")]);
    }

    User::find_or_fail(user.id).await?;
    assert_eq!(count_rows("sessions", user.id).await?, 1);
    assert_eq!(count_rows("personal_access_tokens", user.id).await?, 1);
    disk.assert_exists(&avatar(user.id)).await;
    mail.assert_nothing_sent();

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
