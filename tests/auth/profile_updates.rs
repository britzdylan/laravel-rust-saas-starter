use app::http::handlers::{dashboard, profiles};
use app::models::User;
use laravel::db;
use laravel::testing::prelude::*;

const OLD_PASSWORD: &str = "Secret123";

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").password(OLD_PASSWORD))
        .create()
        .await
}

#[derive(Debug, PartialEq, db::FromRow)]
struct TeamLink {
    team_id: u64,
    name: String,
    personal: bool,
    role: String,
}

async fn team_links(user_id: u64) -> laravel::Result<Vec<TeamLink>> {
    db::query!(
        "SELECT t.id AS team_id, t.name, t.personal, tu.role::text AS role \
         FROM teams t JOIN team_user tu ON tu.team_id = t.id \
         WHERE tu.user_id = {user_id} ORDER BY t.id"
    )
    .select_as::<TeamLink>()
    .await
}

#[laravel::test]
async fn changing_the_profile_name_keeps_the_personal_team_name(app: Application) -> laravel::Result<()> {
    let user = User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").password(OLD_PASSWORD))
        .create()
        .await?;
    let links_before = team_links(user.id).await?;
    assert_eq!(links_before.len(), 1);
    assert_eq!(links_before[0].name, "Ada Lovelace");
    let saved_before = User::find_or_fail(user.id).await?;
    assert_eq!(saved_before.current_team_id, Some(links_before[0].team_id));

    let session = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", OLD_PASSWORD)])
        .await;
    session.assert_redirect_to_route(dashboard::show, ());

    let response = app
        .post("/settings/profile")
        .with_cookies_from(&session)
        .from("/settings/profile")
        .form([("first_name", "Ada"), ("last_name", "Byron")])
        .await;

    response
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your profile has been saved.")
        .assert_authenticated_as(&user);

    let updated = User::find_or_fail(user.id).await?;
    assert_eq!(updated.first_name, "Ada");
    assert_eq!(updated.last_name, "Byron");

    let links_after = team_links(user.id).await?;
    assert_eq!(links_after, links_before);
    assert_eq!(links_after[0].name, "Ada Lovelace");
    assert_eq!(links_after[0].role, "owner");
    assert!(links_after[0].personal);
    assert_eq!(updated.current_team_id, Some(links_before[0].team_id));
    assert_eq!(db::table("teams").count().await?, 1);
    assert_eq!(db::table("team_user").count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_signed_in_user_sees_the_profile_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/profile")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Profile")
        .equals("languages", json!([{ "code": "en", "name": "English" }]));

    Ok(())
}

#[laravel::test]
async fn users_can_change_their_name(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = ada().await?;
    let session = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", OLD_PASSWORD)])
        .await;
    session.assert_redirect_to_route(dashboard::show, ());

    let response = app
        .post("/settings/profile")
        .with_cookies_from(&session)
        .from("/settings/profile")
        .form([
            ("first_name", "Grace"),
            ("last_name", "Hopper"),
            ("email", "other@example.com"),
            ("email_verified_at", "2000-01-01T00:00:00Z"),
            ("id", "999999"),
            ("password", "Hacked999"),
            ("remember_token", "hacked-token"),
            ("created_at", "2000-01-01T00:00:00Z"),
            ("updated_at", "2000-01-01T00:00:00Z"),
        ])
        .await;

    response
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your profile has been saved.")
        .assert_authenticated_as(&user);

    let updated = User::find_or_fail(user.id).await?;

    assert_eq!(updated.first_name, "Grace");
    assert_eq!(updated.last_name, "Hopper");
    assert_eq!(updated.email, user.email);
    assert_eq!(updated.email_verified_at, user.email_verified_at);
    assert_eq!(updated.id, user.id);
    assert_eq!(updated.remember_token, user.remember_token);
    assert_eq!(updated.created_at, user.created_at);
    assert_eq!(updated.updated_at, user.updated_at);
    assert_eq!(updated.locale, user.locale);
    assert!(updated.email_verified_at.is_some());

    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&response)
        .await
        .assert_inertia()
        .equals("auth.user.first_name", "Grace")
        .equals("auth.user.last_name", "Hopper");

    // The old password still signs in, and the new name shows after sign-in.
    let sign_in = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", OLD_PASSWORD)])
        .await;
    sign_in
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&updated);

    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&sign_in)
        .await
        .assert_inertia()
        .equals("auth.user.first_name", "Grace")
        .equals("auth.user.last_name", "Hopper");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "Hacked999")])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn profile_names_use_the_sign_up_rules(app: Application) -> laravel::Result<()> {
    let user = ada().await?;
    let long = "a".repeat(31);

    let empty = app
        .post("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .form([("first_name", ""), ("last_name", "")])
        .await;

    empty
        .assert_redirect_to("/settings/profile")
        .assert_invalid_messages(&[
            ("first_name", "The first name field is required."),
            ("last_name", "The last name field is required."),
        ])
        .assert_session_missing("status");

    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.first_name, "Ada");
    assert_eq!(unchanged.last_name, "Lovelace");

    let first_too_long = app
        .post("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .form([("first_name", long.as_str()), ("last_name", "Lovelace")])
        .await;

    first_too_long
        .assert_redirect_to("/settings/profile")
        .assert_invalid(&["first_name"])
        .assert_valid(&["last_name"])
        .assert_invalid_messages(&[(
            "first_name",
            "The first name field must not be greater than 30 characters.",
        )])
        .assert_session_missing("status");

    let last_too_long = app
        .post("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .form([("first_name", "Grace"), ("last_name", long.as_str())])
        .await;

    last_too_long
        .assert_redirect_to("/settings/profile")
        .assert_invalid(&["last_name"])
        .assert_valid(&["first_name"])
        .assert_invalid_messages(&[(
            "last_name",
            "The last name field must not be greater than 30 characters.",
        )])
        .assert_session_missing("status");

    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.first_name, "Ada");
    assert_eq!(unchanged.last_name, "Lovelace");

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
