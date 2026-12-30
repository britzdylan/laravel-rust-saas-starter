use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn users_can_log_in_and_the_session_works_on_web_routes_too(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let response = app
        .post("/api/auth/login")
        .json(json!({ "email": user.email, "password": "password" }))
        .await;

    response
        .assert_ok()
        .assert_json(json!({ "success": true, "message": "M_AUTH_LOGIN", "data": { "id": user.id } }))
        .assert_authenticated_as(&user);

    app.get("/api/auth/me").with_cookies_from(&response).await.assert_ok();
    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&response)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_is_invalid_credentials(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/api/auth/login")
        .json(json!({ "email": user.email, "password": "wrong" }))
        .await
        .assert_unauthorized()
        .assert_json(json!({ "success": false, "message": "E_INVALID_CREDENTIALS" }))
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn logins_are_throttled_after_five_attempts(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..5 {
        app.post("/api/auth/login")
            .json(json!({ "email": user.email, "password": "wrong" }))
            .await;
    }

    app.post("/api/auth/login")
        .json(json!({ "email": user.email, "password": "password" }))
        .await
        .assert_too_many_requests()
        .assert_json(json!({ "success": false, "message": "E_TOO_MANY_REQUESTS" }))
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn users_can_log_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let login = app
        .post("/api/auth/login")
        .json(json!({ "email": user.email, "password": "password" }))
        .await;

    let logout = app.delete("/api/auth/logout").with_cookies_from(&login).await;

    logout
        .assert_ok()
        .assert_json(json!({ "success": true, "message": "M_AUTH_LOGOUT", "data": null }))
        .assert_guest();

    app.get("/api/auth/me")
        .with_cookies_from(&logout)
        .await
        .assert_unauthorized();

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
