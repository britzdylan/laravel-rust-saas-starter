use app::http::handlers::{email_verifications, team_dashboards};
use app::models::{Team, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn permissions(role: &str) -> Value {
    let owner = role == "owner";
    let member = owner || role == "member";

    json!({
        "view": member,
        "manage_billing": owner,
        "manage_members": owner,
        "update": owner,
        "delete": owner,
    })
}

fn personal_permissions(role: &str) -> Value {
    let mut permissions = permissions(role);
    permissions["delete"] = json!(false);

    permissions
}

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace"))
        .create()
        .await
}

async fn grace() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Grace").last_name("Hopper"))
        .create()
        .await
}

/// The team of the user's `current_team_id`, read from the database.
async fn current_team_of(user: &User) -> laravel::Result<Team> {
    let user = User::find_or_fail(user.id).await?;

    Team::find_or_fail(
        user.current_team_id
            .unwrap_or_else(|| panic!("{} has no current team", user.email)),
    )
    .await
}

fn dashboard_url(team: &Team) -> String {
    format!("/teams/{}/dashboard", team.id)
}

fn summary(team: &Team, role: &str) -> Value {
    json!({ "id": team.id, "name": team.name, "role": role })
}

#[laravel::test]
async fn an_owner_opens_the_dashboard_of_their_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let response = app.get(dashboard_url(&acme)).acting_as(&ada).await;

    response
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals(
            "current_team",
            json!({ "id": acme.id, "name": "Acme", "personal": false, "role": "owner" }),
        )
        .equals("teams.0", summary(&acme, "owner"))
        .equals("team_permissions", permissions("owner"))
        .missing("auth.user.current_team_id");

    Ok(())
}

#[laravel::test]
async fn a_member_opens_the_dashboard_of_their_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    app.get(dashboard_url(&acme))
        .acting_as(&grace)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals(
            "current_team",
            json!({ "id": acme.id, "name": "Acme", "personal": false, "role": "member" }),
        )
        .equals("teams.0", summary(&acme, "member"))
        .equals("team_permissions", permissions("member"));

    Ok(())
}

#[laravel::test]
async fn the_dashboard_redirects_to_the_current_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let personal = current_team_of(&ada).await?;
    assert_eq!(personal.name, "Ada Lovelace");
    assert!(personal.personal);

    app.get("/dashboard")
        .acting_as(&ada)
        .await
        .assert_redirect_to_route(team_dashboards::show, &personal);

    app.get(dashboard_url(&personal))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals(
            "current_team",
            json!({ "id": personal.id, "name": "Ada Lovelace", "personal": true, "role": "owner" }),
        )
        .equals("team_permissions", personal_permissions("owner"));

    Ok(())
}

#[laravel::test]
async fn the_dashboard_falls_back_to_the_personal_team_of_a_stale_current_team(
    app: Application,
) -> laravel::Result<()> {
    let ada = ada().await?;
    let personal = current_team_of(&ada).await?;
    let other = User::factory().create().await?;
    let team_of_other = current_team_of(&other).await?;
    let mut ada_with_stale_team = User::find_or_fail(ada.id).await?;
    update!(ada_with_stale_team {
        current_team_id: Some(team_of_other.id)
    })
    .await?;

    app.get("/dashboard")
        .acting_as(&ada_with_stale_team)
        .await
        .assert_redirect_to_route(team_dashboards::show, &personal);

    app.get("/settings/profile")
        .acting_as(&ada_with_stale_team)
        .await
        .assert_ok()
        .assert_inertia()
        .equals(
            "current_team",
            json!({ "id": personal.id, "name": "Ada Lovelace", "personal": true, "role": "owner" }),
        );

    Ok(())
}

#[laravel::test]
async fn a_user_who_is_not_a_member_gets_a_404_on_a_team_page(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let response = app.get(dashboard_url(&acme)).acting_as(&outsider).await;

    response
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404)
        .equals("current_team", Value::Null)
        .satisfies("teams", |teams: Vec<Value>| {
            teams.iter().all(|team| team["id"] != json!(acme.id))
        })
        .equals("team_permissions", permissions("none"));

    assert!(!response.text().contains("Acme"), "the response names the team");

    Ok(())
}

#[laravel::test]
async fn an_unknown_or_non_numeric_team_id_gets_a_404(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    for path in ["/teams/999999999/dashboard", "/teams/abc/dashboard"] {
        app.get(path)
            .acting_as(&grace)
            .await
            .assert_not_found()
            .assert_inertia()
            .component("Error")
            .equals("error.status", 404);
    }

    Ok(())
}

#[laravel::test]
async fn an_unverified_user_is_sent_to_the_verification_notice(app: Application) -> laravel::Result<()> {
    let unverified = User::factory().unverified().create().await?;
    let team = current_team_of(&unverified).await?;

    for path in [dashboard_url(&team), "/dashboard".to_owned()] {
        app.get(path)
            .acting_as(&unverified)
            .await
            .assert_redirect_to_route(email_verifications::create, ());
    }

    Ok(())
}

#[laravel::test]
async fn a_page_outside_the_team_route_gets_the_current_team_of_the_user(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let personal = current_team_of(&ada).await?;

    app.get("/settings/profile")
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Profile")
        .equals(
            "current_team",
            json!({ "id": personal.id, "name": "Ada Lovelace", "personal": true, "role": "owner" }),
        )
        .equals("teams", json!([summary(&personal, "owner")]))
        .equals("team_permissions", personal_permissions("owner"));

    Ok(())
}

#[laravel::test]
async fn teams_are_ordered_by_name_then_id(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let personal = current_team_of(&ada).await?;
    let acme = Team::factory().named("Acme").member(&ada).create().await?;

    app.get("/settings/profile")
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .equals(
            "teams",
            json!([
                { "id": acme.id, "name": "Acme", "role": "member" },
                { "id": personal.id, "name": "Ada Lovelace", "role": "owner" },
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn the_team_in_the_url_is_the_current_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let personal = current_team_of(&grace).await?;

    app.get(dashboard_url(&acme))
        .acting_as(&grace)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals(
            "current_team",
            json!({ "id": acme.id, "name": "Acme", "personal": false, "role": "member" }),
        );

    assert_ne!(acme.id, personal.id);

    Ok(())
}
