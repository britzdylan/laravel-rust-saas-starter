use std::sync::{Arc, Mutex};

use app::actions::team_deletion::{TeamClosureStep, TeamClosureSteps};
use app::http::handlers::{team_dashboards, team_settings};
use app::models::{Team, User};
use laravel::db::{self, col};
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

fn personal_permissions() -> Value {
    json!({
        "view": true,
        "manage_billing": true,
        "manage_members": true,
        "update": true,
        "delete": false,
    })
}

fn page_title(title: &str) -> String {
    format!("{title} · {}", laravel::config().app.name)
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

fn settings_url(team: &Team) -> String {
    format!("/teams/{}/settings", team.id)
}

fn switch_url(team: &Team) -> String {
    format!("/teams/{}/switch", team.id)
}

fn summary(team: &Team, role: &str) -> Value {
    json!({ "id": team.id, "name": team.name, "role": role })
}

fn current_team(team: &Team, role: &str) -> Value {
    json!({ "id": team.id, "name": team.name, "personal": team.personal, "role": role })
}

#[derive(Debug, PartialEq, db::FromRow)]
struct MembershipRow {
    user_id: u64,
    role: String,
}

async fn memberships(team_id: u64) -> laravel::Result<Vec<MembershipRow>> {
    db::query!("SELECT user_id, role::text AS role FROM team_user WHERE team_id = {team_id} ORDER BY user_id")
        .select_as::<MembershipRow>()
        .await
}

async fn team_count() -> laravel::Result<u64> {
    db::table("teams").count().await
}

async fn membership_count() -> laravel::Result<u64> {
    db::table("team_user").count().await
}

async fn team_named(name: &str) -> laravel::Result<Team> {
    Team::query().filter(Team::name.eq(name)).first_or_fail().await
}

fn assert_no_page_props(page: &laravel::inertia::AssertablePage) {
    assert_only_page_props(page, &[]);
}

fn assert_only_page_props(page: &laravel::inertia::AssertablePage, expected: &[&str]) {
    let shared = &page.page().metadata.shared_props;
    let mut own: Vec<&str> = page
        .page()
        .props
        .keys()
        .map(String::as_str)
        .filter(|key| !shared.iter().any(|name| name.as_str() == *key))
        .collect();
    own.sort_unstable();

    let mut expected = expected.to_vec();
    expected.sort_unstable();

    assert_eq!(own, expected, "the page has its own props: {own:?}");
}

#[laravel::test]
async fn a_user_switches_the_current_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let personal = current_team_of(&ada).await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    app.get("/settings/profile")
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("current_team", current_team(&personal, "owner"))
        .equals("teams", json!([summary(&acme, "owner"), summary(&personal, "owner")]));

    app.post(switch_url(&acme))
        .acting_as(&ada)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme);

    let selected = User::find_or_fail(ada.id).await?;
    assert_eq!(selected.current_team_id, Some(acme.id));

    app.get(dashboard_url(&acme))
        .acting_as(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("current_team", current_team(&acme, "owner"))
        .equals("team_permissions", permissions("owner"));

    app.get("/settings/profile")
        .acting_as(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("current_team", current_team(&acme, "owner"));

    app.post(switch_url(&personal))
        .acting_as(&selected)
        .await
        .assert_redirect_to_route(team_dashboards::show, &personal);

    let back = User::find_or_fail(ada.id).await?;
    assert_eq!(back.current_team_id, Some(personal.id));

    app.get(dashboard_url(&personal))
        .acting_as(&back)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("current_team", current_team(&personal, "owner"))
        .equals("team_permissions", personal_permissions());

    Ok(())
}

#[laravel::test]
async fn a_member_switches_to_a_team_and_gets_member_permissions(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let personal = current_team_of(&grace).await?;

    app.post(switch_url(&acme))
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme);

    let selected = User::find_or_fail(grace.id).await?;
    assert_eq!(selected.current_team_id, Some(acme.id));

    app.get(dashboard_url(&acme))
        .acting_as(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("current_team", current_team(&acme, "member"))
        .equals("team_permissions.view", true)
        .equals("team_permissions.manage_billing", false)
        .equals("team_permissions.manage_members", false)
        .equals("team_permissions.update", false)
        .equals("team_permissions.delete", false);

    assert_ne!(acme.id, personal.id);

    Ok(())
}

#[laravel::test]
async fn a_user_who_is_not_a_member_cannot_switch_teams(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let before = User::find_or_fail(outsider.id).await?.current_team_id;

    app.post(switch_url(&acme))
        .acting_as(&outsider)
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);

    let after = User::find_or_fail(outsider.id).await?;
    assert_eq!(after.current_team_id, before);

    for path in ["/teams/999999999/switch", "/teams/abc/switch"] {
        app.post(path)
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
async fn a_guest_or_unverified_user_cannot_switch_teams(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let ada_before = User::find_or_fail(ada.id).await?.current_team_id;

    app.post(switch_url(&acme)).await.assert_redirect_to("/login");
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, ada_before);

    let unverified = User::factory().unverified().create().await?;
    let personal = current_team_of(&unverified).await?;
    let before = User::find_or_fail(unverified.id).await?.current_team_id;

    app.post(switch_url(&personal))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");

    assert_eq!(User::find_or_fail(unverified.id).await?.current_team_id, before);

    Ok(())
}

#[laravel::test]
async fn a_signed_in_user_opens_the_create_team_page_and_creates_a_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let personal = current_team_of(&ada).await?;

    let page = app.get("/teams/create").acting_as(&ada).await;
    page.assert_ok().assert_head().title(&page_title("Create team"));
    let inertia = page.assert_inertia();
    inertia.component("teams/Create");
    assert_no_page_props(&inertia);

    let response = app
        .post("/teams")
        .acting_as(&ada)
        .from("/teams/create")
        .form([("name", "Acme")])
        .await;

    let acme = team_named("Acme").await?;
    response.assert_redirect_to_route(team_dashboards::show, &acme);
    assert!(!acme.personal);
    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: ada.id,
            role: "owner".to_owned(),
        }]
    );

    let updated = User::find_or_fail(ada.id).await?;
    assert_eq!(updated.current_team_id, Some(acme.id));

    app.get(dashboard_url(&acme))
        .acting_as(&updated)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("current_team", current_team(&acme, "owner"))
        .equals("team_permissions", permissions("owner"))
        .equals("teams", json!([summary(&acme, "owner"), summary(&personal, "owner")]));

    app.post("/settings/profile")
        .acting_as(&updated)
        .from("/settings/profile")
        .form([("first_name", "Augusta"), ("last_name", "King")])
        .await
        .assert_redirect_to("/settings/profile");

    assert_eq!(Team::find_or_fail(acme.id).await?.name, "Acme");

    Ok(())
}

#[laravel::test]
async fn a_new_team_name_is_validated(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let teams_before = team_count().await?;
    let memberships_before = membership_count().await?;
    let current_before = User::find_or_fail(ada.id).await?.current_team_id;
    let long = "a".repeat(256);
    let cases = [
        ("", "The name field is required."),
        (long.as_str(), "The name field must not be greater than 255 characters."),
    ];

    for (name, message) in cases {
        app.post("/teams")
            .acting_as(&ada)
            .from("/teams/create")
            .form([("name", name)])
            .await
            .assert_redirect_to("/teams/create")
            .assert_invalid(&["name"])
            .assert_invalid_messages(&[("name", message)])
            .assert_session_has_input("name", name);
    }

    assert_eq!(team_count().await?, teams_before);
    assert_eq!(membership_count().await?, memberships_before);
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, current_before);

    Ok(())
}

#[laravel::test]
async fn a_user_cannot_own_more_than_ten_teams(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;

    for index in 0..9 {
        Team::factory()
            .named(format!("Ada Team {index}"))
            .owner(&ada)
            .create()
            .await?;
    }

    let teams_before = team_count().await?;
    let memberships_before = membership_count().await?;
    let current_before = User::find_or_fail(ada.id).await?.current_team_id;

    app.post("/teams")
        .acting_as(&ada)
        .from("/teams/create")
        .form([("name", "Eleventh")])
        .await
        .assert_redirect_to("/teams/create")
        .assert_invalid(&["name"])
        .assert_invalid_messages(&[("name", "You can own at most 10 teams.")]);

    assert_eq!(team_count().await?, teams_before);
    assert_eq!(membership_count().await?, memberships_before);
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, current_before);

    let other = grace().await?;
    for index in 0..8 {
        Team::factory()
            .named(format!("Grace Team {index}"))
            .owner(&other)
            .create()
            .await?;
    }

    app.post("/teams")
        .acting_as(&other)
        .from("/teams/create")
        .form([("name", "Tenth")])
        .await
        .assert_redirect_to_route(team_dashboards::show, &team_named("Tenth").await?);

    let tenth = team_named("Tenth").await?;
    assert_eq!(
        memberships(tenth.id).await?,
        vec![MembershipRow {
            user_id: other.id,
            role: "owner".to_owned(),
        }]
    );
    assert_eq!(User::find_or_fail(other.id).await?.current_team_id, Some(tenth.id));

    Ok(())
}

#[laravel::test]
async fn extra_fields_on_team_create_are_ignored(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let other = grace().await?;
    let personal = current_team_of(&ada).await?;
    let other_current = User::find_or_fail(other.id).await?.current_team_id;

    // Move the sequence past 7 so that the submitted `id` cannot be a real new ID.
    let _: Option<i64> = db::query!(
        "SELECT setval(pg_get_serial_sequence('teams', 'id'), \
         GREATEST((SELECT COALESCE(MAX(id), 0) FROM teams), 10), true)"
    )
    .scalar::<i64>()
    .await?;

    let teams_before = team_count().await?;
    let memberships_before = membership_count().await?;

    app.post("/teams")
        .acting_as(&ada)
        .from("/teams/create")
        .form([
            ("name", "Acme"),
            ("personal", "1"),
            ("id", "7"),
            ("current_team_id", "7"),
        ])
        .await
        .assert_redirect_to_route(team_dashboards::show, &team_named("Acme").await?);

    let acme = team_named("Acme").await?;
    assert_ne!(acme.id, 7);
    assert!(!acme.personal);
    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: ada.id,
            role: "owner".to_owned(),
        }]
    );
    assert_eq!(team_count().await?, teams_before + 1);
    assert_eq!(membership_count().await?, memberships_before + 1);

    let personal_now = Team::find_or_fail(personal.id).await?;
    assert_eq!(personal_now.name, "Ada Lovelace");
    assert!(personal_now.personal);
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, Some(acme.id));
    assert_eq!(User::find_or_fail(other.id).await?.current_team_id, other_current);

    Ok(())
}

#[laravel::test]
async fn a_guest_or_unverified_user_cannot_create_a_team(app: Application) -> laravel::Result<()> {
    let unverified = User::factory().unverified().create().await?;
    let teams_before = team_count().await?;

    app.get("/teams/create").await.assert_redirect_to("/login");
    app.post("/teams")
        .form([("name", "Acme")])
        .await
        .assert_redirect_to("/login");

    app.get("/teams/create")
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    app.post("/teams")
        .acting_as(&unverified)
        .form([("name", "Acme")])
        .await
        .assert_redirect_to("/verify-email");

    assert_eq!(team_count().await?, teams_before);

    Ok(())
}

#[laravel::test]
async fn an_owner_opens_team_settings(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let page = app.get(settings_url(&acme)).acting_as(&ada).await;
    page.assert_ok().assert_head().title(&page_title("Team settings"));
    let inertia = page.assert_inertia();
    inertia
        .component("teams/Settings")
        .equals("current_team", current_team(&acme, "owner"))
        .equals("team_permissions", permissions("owner"))
        .equals("team_permissions.delete", true)
        .equals("invitations", json!([]))
        .equals("api_keys", json!([]));
    assert_only_page_props(&inertia, &["api_keys", "invitations"]);

    Ok(())
}

#[laravel::test]
async fn an_owner_renames_a_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let personal = current_team_of(&ada).await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    app.post(settings_url(&acme))
        .acting_as(&ada)
        .from(&settings_url(&acme))
        .form([("name", "Acme Inc")])
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "Your team has been saved.");

    assert_eq!(Team::find_or_fail(acme.id).await?.name, "Acme Inc");
    assert_eq!(Team::find_or_fail(personal.id).await?.name, "Ada Lovelace");

    app.get(settings_url(&acme))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("teams/Settings")
        .equals(
            "current_team",
            json!({ "id": acme.id, "name": "Acme Inc", "personal": false, "role": "owner" }),
        )
        .equals(
            "teams",
            json!([
                { "id": acme.id, "name": "Acme Inc", "role": "owner" },
                summary(&personal, "owner"),
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn an_owner_renames_a_personal_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let personal = current_team_of(&ada).await?;

    app.get(settings_url(&personal))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("teams/Settings")
        .equals("current_team", current_team(&personal, "owner"))
        .equals("team_permissions.delete", false)
        .equals("team_permissions.update", true);

    app.post(settings_url(&personal))
        .acting_as(&ada)
        .from(&settings_url(&personal))
        .form([("name", "Ada's Team")])
        .await
        .assert_redirect_to_route(team_settings::edit, &personal)
        .assert_session_has("status", "Your team has been saved.");

    assert_eq!(Team::find_or_fail(personal.id).await?.name, "Ada's Team");

    Ok(())
}

#[laravel::test]
async fn a_member_cannot_open_or_change_team_settings(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    for response in [
        app.get(settings_url(&acme)).acting_as(&grace).await,
        app.post(settings_url(&acme))
            .acting_as(&grace)
            .from(&settings_url(&acme))
            .form([("name", "Changed")])
            .await,
        app.delete(settings_url(&acme)).acting_as(&grace).await,
    ] {
        response
            .assert_forbidden()
            .assert_inertia()
            .component("Error")
            .equals("error.status", 403);
    }

    let acme_after = Team::find_or_fail(acme.id).await?;
    assert_eq!(acme_after.name, "Acme");
    assert_eq!(memberships(acme.id).await?.len(), 2);

    Ok(())
}

#[laravel::test]
async fn a_user_who_is_not_a_member_cannot_open_or_change_team_settings(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    for response in [
        app.get(settings_url(&acme)).acting_as(&outsider).await,
        app.post(settings_url(&acme))
            .acting_as(&outsider)
            .from(&settings_url(&acme))
            .form([("name", "Changed")])
            .await,
        app.delete(settings_url(&acme)).acting_as(&outsider).await,
    ] {
        response
            .assert_not_found()
            .assert_inertia()
            .component("Error")
            .equals("error.status", 404);
    }

    let acme_after = Team::find_or_fail(acme.id).await?;
    assert_eq!(acme_after.name, "Acme");
    assert_eq!(memberships(acme.id).await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn a_team_name_is_validated_on_rename(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let long = "a".repeat(256);
    let cases = [
        ("", "The name field is required."),
        (long.as_str(), "The name field must not be greater than 255 characters."),
    ];

    for (name, message) in cases {
        app.post(settings_url(&acme))
            .acting_as(&ada)
            .from(&settings_url(&acme))
            .form([("name", name)])
            .await
            .assert_redirect_to_route(team_settings::edit, &acme)
            .assert_invalid(&["name"])
            .assert_invalid_messages(&[("name", message)])
            .assert_session_has_input("name", name);

        assert_eq!(Team::find_or_fail(acme.id).await?.name, "Acme");
    }

    Ok(())
}

#[laravel::test]
async fn a_guest_or_unverified_user_cannot_use_team_settings(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let unverified = User::factory().unverified().create().await?;

    app.get(settings_url(&acme)).await.assert_redirect_to("/login");
    app.post(settings_url(&acme))
        .form([("name", "Changed")])
        .await
        .assert_redirect_to("/login");
    app.delete(settings_url(&acme)).await.assert_redirect_to("/login");

    app.get(settings_url(&acme))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    app.post(settings_url(&acme))
        .acting_as(&unverified)
        .form([("name", "Changed")])
        .await
        .assert_redirect_to("/verify-email");
    app.delete(settings_url(&acme))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");

    let acme_after = Team::find_or_fail(acme.id).await?;
    assert_eq!(acme_after.name, "Acme");
    assert_eq!(memberships(acme.id).await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn an_owner_deletes_a_team_and_its_members_fall_back_to_their_personal_team(
    app: Application,
) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let ada_personal = current_team_of(&ada).await?;
    let grace_personal = current_team_of(&grace).await?;
    let mut ada_row = User::find_or_fail(ada.id).await?;
    update!(ada_row {
        current_team_id: Some(acme.id)
    })
    .await?;
    let mut grace_row = User::find_or_fail(grace.id).await?;
    update!(grace_row {
        current_team_id: Some(acme.id)
    })
    .await?;

    app.delete(settings_url(&acme))
        .acting_as(&ada_row)
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "The team has been deleted.");

    assert!(Team::find(acme.id).await?.is_none());
    assert_eq!(
        db::table("team_user")
            .filter(col("team_id").eq(acme.id))
            .count()
            .await?,
        0
    );
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, None);
    assert_eq!(User::find_or_fail(grace.id).await?.current_team_id, None);

    app.get("/dashboard")
        .acting_as(&ada_row)
        .await
        .assert_redirect_to_route(team_dashboards::show, &ada_personal);
    app.get("/settings/profile")
        .acting_as(&ada_row)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("current_team", current_team(&ada_personal, "owner"));

    app.get("/dashboard")
        .acting_as(&grace_row)
        .await
        .assert_redirect_to_route(team_dashboards::show, &grace_personal);
    app.get(dashboard_url(&grace_personal))
        .acting_as(&grace_row)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("current_team", current_team(&grace_personal, "owner"));
    app.get("/settings/profile")
        .acting_as(&grace_row)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("current_team", current_team(&grace_personal, "owner"));
    app.get(dashboard_url(&acme))
        .acting_as(&grace_row)
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);

    Ok(())
}

#[laravel::test]
async fn a_failed_closure_step_keeps_the_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let mut ada_row = User::find_or_fail(ada.id).await?;
    update!(ada_row {
        current_team_id: Some(acme.id)
    })
    .await?;
    let mut grace_row = User::find_or_fail(grace.id).await?;
    update!(grace_row {
        current_team_id: Some(acme.id)
    })
    .await?;
    let members_before = memberships(acme.id).await?;

    let ran = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let first: TeamClosureStep = {
        let ran = Arc::clone(&ran);
        let team_id = acme.id;
        Arc::new(move |context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                assert_eq!(context.team_id, team_id);
                ran.lock().unwrap().push("first");
                Ok(())
            })
        })
    };
    let failing: TeamClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |_context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push("second");
                Err(laravel::Error::msg("closure step failed"))
            })
        })
    };
    let third: TeamClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |_context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push("third");
                Ok(())
            })
        })
    };
    app.swap(TeamClosureSteps(vec![
        ("first", first),
        ("second", failing),
        ("third", third),
    ]));

    app.delete(settings_url(&acme))
        .acting_as(&ada_row)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "We couldn't delete your team. Please try again.");

    assert_eq!(*ran.lock().unwrap(), ["first", "second"]);
    assert_eq!(Team::find_or_fail(acme.id).await?.name, "Acme");
    assert_eq!(memberships(acme.id).await?, members_before);
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, Some(acme.id));
    assert_eq!(User::find_or_fail(grace.id).await?.current_team_id, Some(acme.id));
    app.get(dashboard_url(&acme)).acting_as(&ada_row).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn an_owner_cannot_delete_a_personal_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let personal = current_team_of(&ada).await?;
    let members_before = memberships(personal.id).await?;

    app.delete(settings_url(&personal))
        .acting_as(&ada)
        .await
        .assert_forbidden()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 403);

    assert!(Team::find_or_fail(personal.id).await?.personal);
    assert_eq!(memberships(personal.id).await?, members_before);
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, Some(personal.id));
    app.get(dashboard_url(&personal)).acting_as(&ada).await.assert_ok();

    Ok(())
}
