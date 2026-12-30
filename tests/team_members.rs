use app::events::teams::MemberRemoved;
use app::http::handlers::team_dashboards;
use app::models::{Team, User};
use laravel::db;
use laravel::event;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const PASSWORD: &str = "Secret123";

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

fn page_title(title: &str) -> String {
    format!("{title} · {}", laravel::config().app.name)
}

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

async fn grace() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| {
            user.first_name("Grace")
                .last_name("Hopper")
                .email("grace@example.com")
                .password(PASSWORD)
        })
        .create()
        .await
}

async fn bea() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| {
            user.first_name("Bea")
                .last_name("Barker")
                .email("bea@example.com")
                .password(PASSWORD)
        })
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

fn members_url(team: &Team) -> String {
    format!("/teams/{}/members", team.id)
}

fn member_url(team: &Team, member: &User) -> String {
    format!("/teams/{}/members/{}", team.id, member.id)
}

fn membership_url(team: &Team) -> String {
    format!("/teams/{}/membership", team.id)
}

fn dashboard_url(team: &Team) -> String {
    format!("/teams/{}/dashboard", team.id)
}

fn summary(team: &Team, role: &str) -> Value {
    json!({ "id": team.id, "name": team.name, "role": role })
}

fn current_team(team: &Team, role: &str) -> Value {
    json!({ "id": team.id, "name": team.name, "personal": team.personal, "role": role })
}

fn member_entry(user: &User, role: &str) -> Value {
    json!({
        "id": user.id,
        "first_name": user.first_name,
        "last_name": user.last_name,
        "email": user.email,
        "role": role,
    })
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

async fn member_role(team_id: u64, user_id: u64) -> laravel::Result<Option<String>> {
    let rows: Vec<MembershipRow> = db::query!(
        "SELECT user_id, role::text AS role FROM team_user WHERE team_id = {team_id} AND user_id = {user_id}"
    )
    .select_as::<MembershipRow>()
    .await?;

    Ok(rows.into_iter().next().map(|row| row.role))
}

async fn owner_count(team_id: u64) -> laravel::Result<u64> {
    db::query!("SELECT COUNT(*) FROM team_user WHERE team_id = {team_id} AND role = 'owner'")
        .scalar::<i64>()
        .await?
        .map(|count| count as u64)
        .ok_or_else(|| laravel::Error::msg("no owner count"))
}

async fn set_current_team(user: &User, team: &Team) -> laravel::Result<User> {
    let mut row = User::find_or_fail(user.id).await?;
    update!(row {
        current_team_id: Some(team.id)
    })
    .await?;

    Ok(row)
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

fn assert_not_found(response: &TestResponse) {
    response
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);
}

fn assert_forbidden(response: &TestResponse) {
    response
        .assert_forbidden()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 403);
}

#[laravel::test]
async fn an_owner_sees_the_members_of_the_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    let page = app.get(members_url(&acme)).acting_as(&ada).await;
    page.assert_ok().assert_head().title(&page_title("Members"));
    let inertia = page.assert_inertia();
    inertia
        .component("teams/Members")
        .equals(
            "members",
            json!([member_entry(&ada, "owner"), member_entry(&grace, "member")]),
        )
        .equals("current_team", current_team(&acme, "owner"))
        .equals("team_permissions", permissions("owner"));
    assert_only_page_props(&inertia, &["members"]);

    Ok(())
}

#[laravel::test]
async fn a_member_sees_the_members_of_the_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    let page = app.get(members_url(&acme)).acting_as(&grace).await;
    page.assert_ok().assert_head().title(&page_title("Members"));
    let inertia = page.assert_inertia();
    inertia
        .component("teams/Members")
        .equals(
            "members",
            json!([member_entry(&ada, "owner"), member_entry(&grace, "member")]),
        )
        .equals("current_team", current_team(&acme, "member"))
        .equals("team_permissions.manage_members", false);
    assert_only_page_props(&inertia, &["members"]);

    Ok(())
}

#[laravel::test]
async fn a_non_member_cannot_see_the_members_of_a_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    // The route exists for a member before the non-member boundary is checked.
    app.get(members_url(&acme)).acting_as(&grace).await.assert_ok();

    let response = app.get(members_url(&acme)).acting_as(&outsider).await;
    assert_not_found(&response);
    response.assert_dont_see(&grace.email);
    response.assert_dont_see(&ada.email);

    for path in ["/teams/999999999/members", "/teams/abc/members"] {
        let response = app.get(path).acting_as(&grace).await;
        assert_not_found(&response);
        response.assert_dont_see(&ada.email);
    }

    Ok(())
}

#[laravel::test]
async fn a_guest_or_unverified_user_cannot_see_team_members(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let unverified = User::factory().unverified().create().await?;

    app.get(members_url(&acme)).await.assert_redirect_to("/login");
    app.get(members_url(&acme))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");

    Ok(())
}

#[laravel::test]
async fn an_owner_changes_a_member_to_an_owner(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let events = event::fake();

    app.patch(member_url(&acme, &grace))
        .acting_as(&ada)
        .form([("role", "owner")])
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The member's role has been changed.");

    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("owner"));
    events.assert_not_dispatched::<MemberRemoved>();

    app.get(dashboard_url(&acme))
        .acting_as(&grace)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("current_team", current_team(&acme, "owner"))
        .equals("team_permissions.manage_members", true);

    Ok(())
}

#[laravel::test]
async fn an_owner_changes_an_owner_to_a_member(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory().named("Acme").owner(&ada).owner(&grace).create().await?;
    let events = event::fake();

    app.patch(member_url(&acme, &grace))
        .acting_as(&ada)
        .form([("role", "member")])
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The member's role has been changed.");

    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));
    events.assert_not_dispatched::<MemberRemoved>();

    app.get(dashboard_url(&acme))
        .acting_as(&grace)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("current_team", current_team(&acme, "member"))
        .equals("team_permissions.manage_members", false);

    Ok(())
}

#[laravel::test]
async fn a_same_role_change_succeeds_without_changing_the_role(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let events = event::fake();

    app.patch(member_url(&acme, &grace))
        .acting_as(&ada)
        .form([("role", "member")])
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The member's role has been changed.");

    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn an_invalid_role_is_refused(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let events = event::fake();

    app.patch(member_url(&acme, &grace))
        .acting_as(&ada)
        .from(&members_url(&acme))
        .form([("role", "admin")])
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_invalid(&["role"])
        .assert_invalid_messages(&[("role", "The selected role is invalid.")]);
    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));

    app.patch(member_url(&acme, &grace))
        .acting_as(&ada)
        .from(&members_url(&acme))
        .form([] as [(&str, &str); 0])
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_invalid(&["role"])
        .assert_invalid_messages(&[("role", "The role field is required.")]);
    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn a_member_cannot_change_roles(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let unverified = User::factory().unverified().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let events = event::fake();

    for target in [&ada, &grace] {
        let response = app
            .patch(member_url(&acme, target))
            .acting_as(&grace)
            .form([("role", "owner")])
            .await;
        assert_forbidden(&response);
    }

    let response = app
        .patch(member_url(&acme, &ada))
        .acting_as(&outsider)
        .form([("role", "owner")])
        .await;
    assert_not_found(&response);

    app.patch(member_url(&acme, &ada))
        .form([("role", "owner")])
        .await
        .assert_redirect_to("/login");
    app.patch(member_url(&acme, &ada))
        .acting_as(&unverified)
        .form([("role", "owner")])
        .await
        .assert_redirect_to("/verify-email");

    assert_eq!(member_role(acme.id, ada.id).await?.as_deref(), Some("owner"));
    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn a_role_change_for_a_non_member_or_unknown_user_is_not_found(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let before = memberships(acme.id).await?;
    let events = event::fake();

    let response = app
        .patch(member_url(&acme, &outsider))
        .acting_as(&ada)
        .form([("role", "member")])
        .await;
    assert_not_found(&response);

    for path in [
        format!("/teams/{}/members/999999999", acme.id),
        format!("/teams/{}/members/abc", acme.id),
    ] {
        let response = app.patch(&path).acting_as(&ada).form([("role", "member")]).await;
        assert_not_found(&response);
    }

    assert_eq!(memberships(acme.id).await?, before);
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn an_owner_removes_a_member_and_they_lose_access(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let grace_personal = current_team_of(&grace).await?;
    set_current_team(&grace, &acme).await?;
    let events = event::fake();

    app.delete(member_url(&acme, &grace))
        .acting_as(&ada)
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The member has been removed.");

    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: ada.id,
            role: "owner".to_owned(),
        }]
    );
    assert_eq!(
        User::find_or_fail(grace.id).await?.current_team_id,
        Some(grace_personal.id)
    );
    events.assert_dispatched_times::<MemberRemoved>(1);
    events.assert_dispatched_where::<MemberRemoved>(|event| event.team_id == acme.id && event.user_id == grace.id);

    let removed = User::find_or_fail(grace.id).await?;
    for path in [dashboard_url(&acme), members_url(&acme)] {
        let response = app.get(&path).acting_as(&removed).await;
        assert_not_found(&response);
    }
    app.get("/dashboard")
        .acting_as(&removed)
        .await
        .assert_redirect_to_route(team_dashboards::show, &grace_personal);
    app.get(dashboard_url(&grace_personal))
        .acting_as(&removed)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("current_team", current_team(&grace_personal, "owner"))
        .equals("teams", json!([summary(&grace_personal, "owner")]))
        .equals("auth.user.first_name", "Grace");

    Ok(())
}

#[laravel::test]
async fn removing_a_member_keeps_another_current_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let bea = bea().await?;
    let acme = Team::factory().named("Acme").owner(&ada).member(&bea).create().await?;
    let bea_personal = current_team_of(&bea).await?;
    assert_eq!(User::find_or_fail(bea.id).await?.current_team_id, Some(bea_personal.id));
    let events = event::fake();

    app.delete(member_url(&acme, &bea))
        .acting_as(&ada)
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The member has been removed.");

    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: ada.id,
            role: "owner".to_owned(),
        }]
    );
    assert_eq!(User::find_or_fail(bea.id).await?.current_team_id, Some(bea_personal.id));
    events.assert_dispatched_times::<MemberRemoved>(1);
    events.assert_dispatched_where::<MemberRemoved>(|event| event.team_id == acme.id && event.user_id == bea.id);

    Ok(())
}

#[laravel::test]
async fn an_owner_removes_another_owner(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory().named("Acme").owner(&ada).owner(&grace).create().await?;
    let events = event::fake();

    app.delete(member_url(&acme, &grace))
        .acting_as(&ada)
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The member has been removed.");

    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: ada.id,
            role: "owner".to_owned(),
        }]
    );
    events.assert_dispatched_times::<MemberRemoved>(1);
    events.assert_dispatched_where::<MemberRemoved>(|event| event.team_id == acme.id && event.user_id == grace.id);
    let response = app.get(dashboard_url(&acme)).acting_as(&grace).await;
    assert_not_found(&response);

    Ok(())
}

#[laravel::test]
async fn a_member_cannot_remove_members(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let unverified = User::factory().unverified().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let before = memberships(acme.id).await?;
    let events = event::fake();

    for target in [&ada, &grace] {
        let response = app.delete(member_url(&acme, target)).acting_as(&grace).await;
        assert_forbidden(&response);
    }

    let response = app.delete(member_url(&acme, &ada)).acting_as(&outsider).await;
    assert_not_found(&response);

    app.delete(member_url(&acme, &ada)).await.assert_redirect_to("/login");
    app.delete(member_url(&acme, &ada))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");

    assert_eq!(memberships(acme.id).await?, before);
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn removing_a_non_member_or_unknown_user_is_not_found(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let before = memberships(acme.id).await?;
    let events = event::fake();

    let response = app.delete(member_url(&acme, &outsider)).acting_as(&ada).await;
    assert_not_found(&response);

    for path in [
        format!("/teams/{}/members/999999999", acme.id),
        format!("/teams/{}/members/abc", acme.id),
    ] {
        let response = app.delete(&path).acting_as(&ada).await;
        assert_not_found(&response);
    }

    assert_eq!(memberships(acme.id).await?, before);
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn a_member_leaves_a_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let grace_personal = current_team_of(&grace).await?;
    set_current_team(&grace, &acme).await?;
    let events = event::fake();

    let response = app.delete(membership_url(&acme)).acting_as(&grace).await;
    response
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "You left the team.");

    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: ada.id,
            role: "owner".to_owned(),
        }]
    );
    assert_eq!(
        User::find_or_fail(grace.id).await?.current_team_id,
        Some(grace_personal.id)
    );
    events.assert_dispatched_times::<MemberRemoved>(1);
    events.assert_dispatched_where::<MemberRemoved>(|event| event.team_id == acme.id && event.user_id == grace.id);

    let left = User::find_or_fail(grace.id).await?;
    app.get("/dashboard")
        .acting_as(&left)
        .with_cookies_from(&response)
        .await
        .assert_redirect_to_route(team_dashboards::show, &grace_personal)
        .assert_session_has("status", "You left the team.");
    for path in [dashboard_url(&acme), members_url(&acme)] {
        let response = app.get(&path).acting_as(&left).await;
        assert_not_found(&response);
    }
    app.get(dashboard_url(&grace_personal))
        .acting_as(&left)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("teams", json!([summary(&grace_personal, "owner")]))
        .equals("auth.user.first_name", "Grace");

    Ok(())
}

#[laravel::test]
async fn an_owner_leaves_a_team_when_another_owner_remains(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory().named("Acme").owner(&ada).owner(&grace).create().await?;
    let ada_personal = current_team_of(&ada).await?;
    set_current_team(&ada, &acme).await?;
    let events = event::fake();

    app.delete(membership_url(&acme))
        .acting_as(&ada)
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "You left the team.");

    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: grace.id,
            role: "owner".to_owned(),
        }]
    );
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, Some(ada_personal.id));
    events.assert_dispatched_times::<MemberRemoved>(1);
    events.assert_dispatched_where::<MemberRemoved>(|event| event.team_id == acme.id && event.user_id == ada.id);
    let response = app.get(dashboard_url(&acme)).acting_as(&ada).await;
    assert_not_found(&response);

    Ok(())
}

#[laravel::test]
async fn leaving_a_team_keeps_another_current_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let grace_personal = current_team_of(&grace).await?;
    let events = event::fake();

    app.delete(membership_url(&acme))
        .acting_as(&grace)
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "You left the team.");

    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: ada.id,
            role: "owner".to_owned(),
        }]
    );
    assert_eq!(
        User::find_or_fail(grace.id).await?.current_team_id,
        Some(grace_personal.id)
    );
    events.assert_dispatched_times::<MemberRemoved>(1);
    events.assert_dispatched_where::<MemberRemoved>(|event| event.team_id == acme.id && event.user_id == grace.id);

    Ok(())
}

#[laravel::test]
async fn a_non_member_cannot_leave_a_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let unverified = User::factory().unverified().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let before = memberships(acme.id).await?;
    let events = event::fake();

    let response = app.delete(membership_url(&acme)).acting_as(&outsider).await;
    assert_not_found(&response);

    for path in ["/teams/999999999/membership", "/teams/abc/membership"] {
        let response = app.delete(path).acting_as(&grace).await;
        assert_not_found(&response);
    }

    app.delete(membership_url(&acme)).await.assert_redirect_to("/login");
    app.delete(membership_url(&acme))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");

    assert_eq!(memberships(acme.id).await?, before);
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn the_last_owner_cannot_become_a_member(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let events = event::fake();

    app.patch(member_url(&acme, &ada))
        .acting_as(&ada)
        .form([("role", "member")])
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The last owner cannot become a member.");

    assert_eq!(member_role(acme.id, ada.id).await?.as_deref(), Some("owner"));
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn the_last_owner_cannot_be_removed(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let events = event::fake();

    app.delete(member_url(&acme, &ada))
        .acting_as(&ada)
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The last owner cannot be removed.");

    assert_eq!(member_role(acme.id, ada.id).await?.as_deref(), Some("owner"));
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn the_last_owner_cannot_leave_the_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    set_current_team(&ada, &acme).await?;
    let events = event::fake();

    app.delete(membership_url(&acme))
        .acting_as(&ada)
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The last owner cannot leave the team.");

    assert_eq!(member_role(acme.id, ada.id).await?.as_deref(), Some("owner"));
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, Some(acme.id));
    events.assert_not_dispatched::<MemberRemoved>();

    Ok(())
}

#[laravel::test]
async fn a_team_keeps_one_owner_after_demotion_and_removal(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let grace_personal = current_team_of(&grace).await?;
    set_current_team(&grace, &acme).await?;
    let events = event::fake();

    app.patch(member_url(&acme, &grace))
        .acting_as(&ada)
        .form([("role", "member")])
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The member's role has been changed.");
    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));
    assert_eq!(owner_count(acme.id).await?, 1);

    app.delete(member_url(&acme, &grace))
        .acting_as(&ada)
        .await
        .assert_redirect_to(members_url(&acme))
        .assert_session_has("status", "The member has been removed.");
    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: ada.id,
            role: "owner".to_owned(),
        }]
    );
    assert_eq!(owner_count(acme.id).await?, 1);
    assert_eq!(
        User::find_or_fail(grace.id).await?.current_team_id,
        Some(grace_personal.id)
    );
    events.assert_dispatched_times::<MemberRemoved>(1);
    events.assert_dispatched_where::<MemberRemoved>(|event| event.team_id == acme.id && event.user_id == grace.id);

    Ok(())
}
