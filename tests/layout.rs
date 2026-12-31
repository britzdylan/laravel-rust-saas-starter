use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_settings_pages_are_behind_sign_in(app: Application) -> laravel::Result<()> {
    for path in [
        "/settings",
        "/settings/appearance",
        "/settings/profile",
        "/settings/email",
        "/settings/password",
        "/settings/notifications",
        "/settings/delete-account",
    ] {
        app.get(path).await.assert_redirect_to("/login");
    }

    let unverified = User::factory().unverified().create().await?;
    for path in [
        "/settings",
        "/settings/appearance",
        "/settings/profile",
        "/settings/email",
        "/settings/password",
        "/settings/notifications",
        "/settings/delete-account",
    ] {
        app.get(path)
            .acting_as(&unverified)
            .await
            .assert_redirect_to("/verify-email");
    }

    Ok(())
}

#[laravel::test]
async fn settings_opens_the_first_settings_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings")
        .acting_as(&user)
        .await
        .assert_redirect_to("/settings/appearance");

    app.get("/settings/appearance")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Appearance");

    app.get("/settings/profile")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Profile");

    app.get("/settings/email")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Email");

    app.get("/settings/password")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Password");

    app.get("/settings/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Notifications");

    app.get("/settings/delete-account")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/DeleteAccount");

    Ok(())
}

#[laravel::test]
async fn a_page_behind_sign_in_gets_the_data_of_the_layout(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(dashboard_of(&user).await?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Dashboard")
        .equals("auth.user.email", user.email.as_str())
        .equals("auth.user.first_name", user.first_name.as_str());

    Ok(())
}

#[laravel::test]
async fn a_guest_page_has_no_team(app: Application) {
    app.get("/login")
        .await
        .assert_inertia()
        .equals("current_team", serde_json::Value::Null)
        .equals("plan", serde_json::Value::Null)
        .equals("teams", serde_json::json!([]))
        .equals(
            "team_permissions",
            serde_json::json!({
                "view": false,
                "manage_billing": false,
                "manage_members": false,
                "update": false,
                "delete": false,
            }),
        );
}

/// The client keeps the old props on a partial reload. Without `status` in the answer, the toast
/// would show the last message again.
#[laravel::test]
async fn a_partial_reload_also_gets_the_status(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let page = app
        .get(dashboard_of(&user).await?)
        .acting_as(&user)
        .await
        .assert_inertia();

    page.reload_only(&["auth"]).await.has("auth").has("status");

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
