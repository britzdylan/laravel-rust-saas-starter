use std::sync::atomic::{AtomicU64, Ordering};

use app::config::plans::{Limit, PlanLimit, Plans};
use app::http::handlers::{team_dashboards, team_settings};
use app::http::middleware::{plan, team};
use app::mail::TeamInvitation;
use app::models::{Subscription, SubscriptionStatus, Team, TeamMembership, TeamRole, User};
use laravel::auth::Authenticate;
use laravel::db::{self, col};
use laravel::mail;
use laravel::model::{create, joined, update};
use laravel::prelude::Json;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

static SUBSCRIPTION_COUNTER: AtomicU64 = AtomicU64::new(1);

fn next_subscription_id() -> String {
    format!("sub_{}", SUBSCRIPTION_COUNTER.fetch_add(1, Ordering::SeqCst))
}

fn plans_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("CREEM_PRODUCT_ID_PRO_MONTHLY", "prod_pro_monthly"),
            ("CREEM_PRODUCT_ID_PRO_YEARLY", "prod_pro_yearly"),
            ("CREEM_PRODUCT_ID_BUSINESS_MONTHLY", "prod_business_monthly"),
            ("CREEM_PRODUCT_ID_BUSINESS_YEARLY", "prod_business_yearly"),
        ])
        .with_routing(|routing, _| {
            routing
                .api(|route| {
                    route
                        .get("/test/plan-feature/{team}", api_feature)
                        .middleware(Authenticate)
                        .middleware(team::member)
                        .middleware(plan::feature("api_keys"));
                    route
                        .get("/test/webhooks-feature/{team}", api_webhooks)
                        .middleware(Authenticate)
                        .middleware(team::member)
                        .middleware(plan::feature("webhooks"));
                })
                .web(|route| {
                    route
                        .get("/test/plan-feature/{team}", web_feature)
                        .middleware(Authenticate)
                        .middleware(team::member)
                        .middleware(plan::feature("api_keys"));
                });
        })
        .create()
}

async fn api_feature() -> Json<Value> {
    Json(json!({ "handler": "ran" }))
}

async fn api_webhooks() -> Json<Value> {
    Json(json!({ "handler": "ran" }))
}

async fn web_feature() -> Json<Value> {
    Json(json!({ "handler": "ran" }))
}

fn settings_url(team: &Team) -> String {
    format!("/teams/{}/settings", team.id)
}

fn path_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);

    match rest.find('/') {
        Some(start) => rest[start..].to_owned(),
        None => "/".to_owned(),
    }
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct InvitationRow {
    id: u64,
    team_id: u64,
    email: String,
    role: String,
    token_hash: String,
    expires_at: Timestamp,
}

async fn invitation_rows(team_id: u64) -> laravel::Result<Vec<InvitationRow>> {
    db::query!(
        "SELECT id, team_id, email, role::text AS role, token_hash, expires_at \
         FROM invitations WHERE team_id = {team_id} ORDER BY email, id"
    )
    .select_as::<InvitationRow>()
    .await
}

async fn invitation_row(team_id: u64, email: &str) -> laravel::Result<InvitationRow> {
    let email = email.to_lowercase();

    db::query!(
        "SELECT id, team_id, email, role::text AS role, token_hash, expires_at \
         FROM invitations WHERE team_id = {team_id} AND email = {email}"
    )
    .select_one_as::<InvitationRow>()
    .await?
    .ok_or_else(|| laravel::Error::msg(format!("no invitation for `{email}`")))
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct MembershipRow {
    user_id: u64,
    role: String,
}

async fn membership_rows(team_id: u64) -> laravel::Result<Vec<MembershipRow>> {
    db::query!("SELECT user_id, role::text AS role FROM team_user WHERE team_id = {team_id} ORDER BY user_id")
        .select_as::<MembershipRow>()
        .await
}

async fn member_count(team_id: u64) -> laravel::Result<usize> {
    Ok(membership_rows(team_id).await?.len())
}

async fn current_team_id(user_id: u64) -> laravel::Result<Option<u64>> {
    Ok(User::find_or_fail(user_id).await?.current_team_id)
}

async fn user_with_email(email: &str, first_name: &str) -> laravel::Result<User> {
    let email = email.to_owned();
    let first_name = first_name.to_owned();

    User::factory()
        .state(move |user, _| user.first_name(&first_name).last_name("Tester").email(&email))
        .create()
        .await
}

async fn team_with_members(name: &str, owner: &User, members: usize) -> laravel::Result<Team> {
    let mut factory = Team::factory().named(name).owner(owner);

    for _ in 0..members.saturating_sub(1) {
        let member = User::factory().create().await?;
        factory = factory.member(&member);
    }

    factory.create().await
}

async fn attach_member(team: &Team, user: &User) -> laravel::Result<()> {
    team.users()
        .attach((user, joined!(TeamMembership { role: TeamRole::Member })))
        .await
}

async fn create_subscription(
    team_id: u64,
    product_id: &str,
    status: SubscriptionStatus,
) -> laravel::Result<Subscription> {
    create!(Subscription {
        team_id: team_id,
        creem_subscription_id: next_subscription_id(),
        product_id: product_id,
        status: status,
    })
    .await
}

async fn plan_prop(app: &Application, user: &User, team: &Team) -> laravel::Result<Value> {
    let response = app.get(format!("/teams/{}/dashboard", team.id)).acting_as(user).await;
    response.assert_ok();
    let page = response.assert_inertia();

    page.prop("plan")
        .cloned()
        .ok_or_else(|| laravel::Error::msg("the page has no plan prop"))
}

async fn send_invitation(app: &Application, owner: &User, team: &Team, email: &str) -> TestResponse {
    app.post(format!("/teams/{}/invitations", team.id))
        .acting_as(owner)
        .from(&settings_url(team))
        .form([("email", email)])
        .await
}

async fn accept_invitation(app: &Application, user: &User, invitation_path: &str) -> TestResponse {
    app.post(format!("{invitation_path}/accept")).acting_as(user).await
}

fn invitation_link(mail: &laravel::mail::MailFake, address: &str) -> String {
    let queued = mail.queued::<TeamInvitation>();
    let sent = queued
        .iter()
        .rev()
        .find(|sent| sent.has_to(address))
        .unwrap_or_else(|| panic!("no TeamInvitation queued to `{address}`"));

    sent.mailable().url.clone()
}

fn assert_email_error(response: &TestResponse, message: &str) {
    response.assert_invalid(&["email"]);
    let errors = response.session("errors").expect("the response has validation errors");
    assert_eq!(
        errors["default"]["email"],
        json!([message]),
        "unexpected email errors: {errors}"
    );
}

#[laravel::test(app = plans_app)]
async fn the_shared_plan_prop_is_free_without_a_subscription_and_null_without_a_team(
    app: Application,
) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let response = app.get(format!("/teams/{}/dashboard", acme.id)).acting_as(&ada).await;
    response.assert_ok();
    let page = response.assert_inertia();
    assert_eq!(
        page.prop("plan").cloned(),
        Some(json!({ "name": "Free", "features": [], "limits": { "members": 3 } }))
    );

    app.get("/login").await.assert_inertia().equals("plan", Value::Null);

    let no_team = user_with_email("noteam@example.com", "No").await?;
    db::table("team_user")
        .filter(col("user_id").eq(no_team.id))
        .delete()
        .await?;
    let response = app.get("/settings/profile").acting_as(&no_team).await;
    response.assert_ok();
    let page = response.assert_inertia();
    assert_eq!(page.prop("plan").cloned(), Some(Value::Null));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn the_plan_follows_the_route_team_and_its_product_id(app: Application) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let personal = User::find_or_fail(ada.id)
        .await?
        .current_team_id
        .expect("Ada has a personal team");

    let cases = [
        ("prod_pro_monthly", "Pro", json!(["api_keys"]), json!({ "members": 10 })),
        ("prod_pro_yearly", "Pro", json!(["api_keys"]), json!({ "members": 10 })),
        (
            "prod_business_monthly",
            "Business",
            json!(["api_keys", "webhooks"]),
            json!({ "members": "unlimited" }),
        ),
        (
            "prod_business_yearly",
            "Business",
            json!(["api_keys", "webhooks"]),
            json!({ "members": "unlimited" }),
        ),
    ];

    for (index, (product_id, name, features, limits)) in cases.into_iter().enumerate() {
        let team = Team::factory()
            .named(format!("Acme {index}"))
            .owner(&ada)
            .create()
            .await?;
        create_subscription(team.id, product_id, SubscriptionStatus::Active).await?;

        let plan = plan_prop(&app, &ada, &team).await?;
        assert_eq!(
            plan,
            json!({ "name": name, "features": features, "limits": limits }),
            "product id {product_id}"
        );
        assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, Some(personal));
    }

    let personal_team = Team::find_or_fail(personal).await?;
    let personal_plan = plan_prop(&app, &ada, &personal_team).await?;
    assert_eq!(personal_plan["name"], "Free");

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn only_active_subscription_statuses_count_as_active(app: Application) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let mut subscription = create_subscription(acme.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;

    let cases = [
        ("active", SubscriptionStatus::Active, true),
        ("trialing", SubscriptionStatus::Trialing, true),
        ("paid", SubscriptionStatus::Paid, true),
        ("scheduled_cancel", SubscriptionStatus::ScheduledCancel, true),
        ("paused", SubscriptionStatus::Paused, false),
        ("expired", SubscriptionStatus::Expired, false),
        ("canceled", SubscriptionStatus::Canceled, false),
    ];

    for (name, status, active) in cases {
        update!(subscription { status: status }).await?;

        let plan = plan_prop(&app, &ada, &acme).await?;
        let expected = if active { "Pro" } else { "Free" };
        assert_eq!(plan["name"], expected, "status {name}");
        assert_eq!(
            plan["limits"]["members"],
            if active { json!(10) } else { json!(3) },
            "status {name}"
        );
    }

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn the_newest_active_subscription_is_used(app: Application) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    create_subscription(acme.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;
    create_subscription(acme.id, "prod_business_monthly", SubscriptionStatus::Canceled).await?;

    let plan = plan_prop(&app, &ada, &acme).await?;
    assert_eq!(plan["name"], "Pro");

    create_subscription(acme.id, "prod_business_monthly", SubscriptionStatus::Active).await?;

    let plan = plan_prop(&app, &ada, &acme).await?;
    assert_eq!(plan["name"], "Business");
    assert_eq!(plan["limits"]["members"], "unlimited");

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn an_unknown_or_empty_product_id_is_free_and_a_name_never_matches(app: Application) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;

    let empty = Team::factory().named("Empty").owner(&ada).create().await?;
    create_subscription(empty.id, "", SubscriptionStatus::Active).await?;
    assert_eq!(plan_prop(&app, &ada, &empty).await?["name"], "Free");

    let unknown = Team::factory().named("Unknown").owner(&ada).create().await?;
    create_subscription(unknown.id, "prod_unknown", SubscriptionStatus::Active).await?;
    assert_eq!(plan_prop(&app, &ada, &unknown).await?["name"], "Free");

    for value in ["", "Free", "Pro", "Business", "prod_unknown", "prod_pro_monthly "] {
        assert!(
            Plans::plan_for_product_id(value).is_none(),
            "`{value}` must not match a plan"
        );
    }

    for product in ["prod_pro_monthly", "prod_pro_yearly"] {
        let plan = Plans::plan_for_product_id(product).expect("Pro product id");
        assert_eq!(serde_json::to_value(plan)?["name"], "Pro");
    }
    for product in ["prod_business_monthly", "prod_business_yearly"] {
        let plan = Plans::plan_for_product_id(product).expect("Business product id");
        assert_eq!(serde_json::to_value(plan)?["name"], "Business");
    }

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn an_outsider_cannot_see_a_team_plan(app: Application) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let outsider = user_with_email("outsider@example.com", "Outsider").await?;
    let free = Team::factory().named("Free Team").owner(&ada).create().await?;
    let active = Team::factory().named("Active Team").owner(&ada).create().await?;
    create_subscription(active.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let unknown = Team::factory().named("Unknown Team").owner(&ada).create().await?;
    create_subscription(unknown.id, "prod_unknown", SubscriptionStatus::Active).await?;

    for team in [&free, &active, &unknown] {
        let response = app
            .get(format!("/teams/{}/dashboard", team.id))
            .acting_as(&outsider)
            .await;
        response.assert_not_found();
        let page = response.assert_inertia();
        assert_eq!(page.page().component, "Error");
        assert_eq!(page.prop("error.status").cloned(), Some(json!(404)));
        assert_eq!(page.prop("plan").cloned(), Some(Value::Null));
        let text = response.text();
        assert!(!text.contains(&team.name), "the response names the team");
    }

    app.get("/login").await.assert_inertia().equals("plan", Value::Null);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_plan_feature_route_allows_teams_with_the_feature(app: Application) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let pro = Team::factory().named("Pro").owner(&ada).create().await?;
    create_subscription(pro.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let business = Team::factory().named("Business").owner(&ada).create().await?;
    create_subscription(business.id, "prod_business_monthly", SubscriptionStatus::Active).await?;

    for team in [&pro, &business] {
        app.get(format!("/api/test/plan-feature/{}", team.id))
            .acting_as(&ada)
            .await
            .assert_ok()
            .assert_json(json!({ "handler": "ran" }));
    }

    app.get(format!("/api/test/webhooks-feature/{}", business.id))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({ "handler": "ran" }));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_plan_feature_route_refuses_teams_without_the_feature(app: Application) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let free = Team::factory().named("Free").owner(&ada).create().await?;
    let mut without_api_keys = vec![free];

    for (name, status) in [
        ("Paused", SubscriptionStatus::Paused),
        ("Expired", SubscriptionStatus::Expired),
        ("Canceled", SubscriptionStatus::Canceled),
    ] {
        let team = Team::factory().named(name).owner(&ada).create().await?;
        create_subscription(team.id, "prod_pro_monthly", status).await?;
        without_api_keys.push(team);
    }

    let unknown = Team::factory().named("Unknown").owner(&ada).create().await?;
    create_subscription(unknown.id, "prod_unknown", SubscriptionStatus::Active).await?;
    without_api_keys.push(unknown);

    let pro = Team::factory().named("Pro").owner(&ada).create().await?;
    create_subscription(pro.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;

    let refused = json!({ "success": false, "message": "E_PLAN_REQUIRED", "status": 403 });
    for team in &without_api_keys {
        let response = app
            .get(format!("/api/test/plan-feature/{}", team.id))
            .acting_as(&ada)
            .await;
        response.assert_forbidden().assert_json(refused.clone());
        assert!(
            !response.text().contains("handler"),
            "the route handler ran for team {}",
            team.id
        );
    }

    let response = app
        .get(format!("/api/test/webhooks-feature/{}", pro.id))
        .acting_as(&ada)
        .await;
    response.assert_forbidden().assert_json(refused);
    assert!(
        !response.text().contains("handler"),
        "the webhooks route handler ran for the Pro team"
    );

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn membership_and_authentication_checks_run_before_the_plan_feature(app: Application) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let outsider = user_with_email("outsider@example.com", "Outsider").await?;
    let free = Team::factory().named("Free").owner(&ada).create().await?;

    for prefix in ["/api/test/plan-feature", "/api/test/webhooks-feature"] {
        let path = format!("{prefix}/{}", free.id);

        app.get(&path)
            .acting_as(&outsider)
            .await
            .assert_not_found()
            .assert_json(json!({ "success": false, "message": "E_NOT_FOUND", "status": 404 }));

        app.get(&path)
            .await
            .assert_status(401)
            .assert_json(json!({ "success": false, "message": "E_UNAUTHENTICATED", "status": 401 }));
    }

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_web_plan_feature_route_shows_the_forbidden_error_page(app: Application) -> laravel::Result<()> {
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let free = Team::factory().named("Free").owner(&ada).create().await?;
    let pro = Team::factory().named("Pro").owner(&ada).create().await?;
    create_subscription(pro.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;

    let response = app.get(format!("/test/plan-feature/{}", free.id)).acting_as(&ada).await;
    response.assert_forbidden();
    let page = response.assert_inertia();
    assert_eq!(page.page().component, "Error");
    assert_eq!(page.prop("error.status").cloned(), Some(json!(403)));

    app.get(format!("/test/plan-feature/{}", pro.id))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({ "handler": "ran" }));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_free_team_can_invite_and_accept_to_the_third_member(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let bea = user_with_email("bea@example.com", "Bea").await?;
    let grace = user_with_email("grace@example.com", "Grace").await?;
    let acme = Team::factory().named("Acme").owner(&ada).member(&bea).create().await?;
    assert_eq!(member_count(acme.id).await?, 2);

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");

    let rows = invitation_rows(acme.id).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);
    let path = path_of(&invitation_link(&mail, &grace.email));

    accept_invitation(&app, &grace, &path)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");

    assert_eq!(member_count(acme.id).await?, 3);
    assert_eq!(current_team_id(grace.id).await?, Some(acme.id));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_business_team_has_no_member_limit(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let grace = user_with_email("grace@example.com", "Grace").await?;
    let acme = team_with_members("Acme", &ada, 4).await?;
    create_subscription(acme.id, "prod_business_monthly", SubscriptionStatus::Active).await?;

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    assert_eq!(invitation_rows(acme.id).await?.len(), 1);

    let path = path_of(&invitation_link(&mail, &grace.email));
    accept_invitation(&app, &grace, &path)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");

    assert_eq!(member_count(acme.id).await?, 5);
    assert_eq!(current_team_id(grace.id).await?, Some(acme.id));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_downgrade_keeps_members_and_refuses_invitations_and_pending_accepts(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let pending = user_with_email("pending@example.com", "Pending").await?;
    let acme = team_with_members("Acme", &ada, 4).await?;
    let mut subscription = create_subscription(acme.id, "prod_business_monthly", SubscriptionStatus::Active).await?;

    send_invitation(&app, &ada, &acme, &pending.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let rows = invitation_rows(acme.id).await?;
    assert_eq!(rows.len(), 1);
    let pending_row = rows[0].clone();
    let pending_path = path_of(&invitation_link(&mail, &pending.email));
    let pending_team = current_team_id(pending.id).await?;

    let members = membership_rows(acme.id).await?;
    let mut member_teams = Vec::new();
    for member in &members {
        member_teams.push((member.user_id, current_team_id(member.user_id).await?));
    }

    update!(subscription {
        status: SubscriptionStatus::Canceled
    })
    .await?;

    let plan = plan_prop(&app, &ada, &acme).await?;
    assert_eq!(plan["name"], "Free");
    assert_eq!(member_count(acme.id).await?, 4);
    for (user_id, team) in &member_teams {
        assert_eq!(current_team_id(*user_id).await?, *team);
    }

    let response = send_invitation(&app, &ada, &acme, "new@example.com").await;
    response.assert_redirect_to(settings_url(&acme));
    assert_email_error(&response, "This team has reached its member limit.");
    assert_eq!(invitation_rows(acme.id).await?, vec![pending_row.clone()]);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    let response = accept_invitation(&app, &pending, &pending_path).await;
    response
        .assert_redirect_to(&pending_path)
        .assert_session_has("status", "This team has reached its member limit.");
    assert_eq!(member_count(acme.id).await?, 4);
    assert_eq!(invitation_rows(acme.id).await?, vec![pending_row]);
    assert_eq!(current_team_id(pending.id).await?, pending_team);
    for (user_id, team) in &member_teams {
        assert_eq!(current_team_id(*user_id).await?, *team);
    }

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_free_team_at_the_member_limit_refuses_a_new_invitation(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let acme = team_with_members("Acme", &ada, 3).await?;

    let response = send_invitation(&app, &ada, &acme, "new@example.com").await;
    response.assert_redirect_to(settings_url(&acme));
    assert_email_error(&response, "This team has reached its member limit.");
    response.assert_session_has_input("email", "new@example.com");
    assert!(invitation_rows(acme.id).await?.is_empty());
    assert!(mail.queued::<TeamInvitation>().is_empty());
    assert!(mail.sent::<TeamInvitation>().is_empty());

    let room = team_with_members("Room", &ada, 2).await?;
    send_invitation(&app, &ada, &room, "invite@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &room)
        .assert_session_has("status", "The invitation has been sent.");
    assert_eq!(invitation_rows(room.id).await?.len(), 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_pending_invitation_refused_at_the_limit_works_when_the_team_has_room(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let grace = user_with_email("grace@example.com", "Grace").await?;
    let acme = team_with_members("Acme", &ada, 2).await?;
    let grace_team = current_team_id(grace.id).await?;

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let row = invitation_row(acme.id, &grace.email).await?;
    let path = path_of(&invitation_link(&mail, &grace.email));

    let third = user_with_email("third@example.com", "Third").await?;
    attach_member(&acme, &third).await?;
    assert_eq!(member_count(acme.id).await?, 3);

    let response = accept_invitation(&app, &grace, &path).await;
    response
        .assert_redirect_to(&path)
        .assert_session_has("status", "This team has reached its member limit.");
    assert_eq!(member_count(acme.id).await?, 3);
    assert_eq!(invitation_rows(acme.id).await?, vec![row.clone()]);
    assert_eq!(current_team_id(grace.id).await?, grace_team);

    create_subscription(acme.id, "prod_business_monthly", SubscriptionStatus::Active).await?;

    accept_invitation(&app, &grace, &path)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");
    assert_eq!(member_count(acme.id).await?, 4);
    assert!(invitation_rows(acme.id).await?.is_empty());
    assert_eq!(current_team_id(grace.id).await?, Some(acme.id));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn the_existing_invitation_errors_win_over_the_member_limit(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let bea = user_with_email("bea@example.com", "Bea").await?;
    let grace = user_with_email("grace@example.com", "Grace").await?;
    let acme = Team::factory().named("Acme").owner(&ada).member(&bea).create().await?;

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    send_invitation(&app, &ada, &acme, "pending@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    assert_eq!(mail.queued::<TeamInvitation>().len(), 2);

    attach_member(&acme, &grace).await?;
    assert_eq!(member_count(acme.id).await?, 3);
    let before = invitation_rows(acme.id).await?;

    let response = send_invitation(&app, &ada, &acme, &grace.email).await;
    response.assert_redirect_to(settings_url(&acme));
    assert_email_error(&response, "This person is already a member of this team.");

    let response = send_invitation(&app, &ada, &acme, "pending@example.com").await;
    response.assert_redirect_to(settings_url(&acme));
    assert_email_error(&response, "An invitation has already been sent to this email address.");

    assert_eq!(invitation_rows(acme.id).await?, before);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 2);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_pro_team_obeys_its_own_member_limit(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with_email("ada@example.com", "Ada").await?;
    let grace = user_with_email("grace@example.com", "Grace").await?;
    let pending = user_with_email("pending@example.com", "Pending").await?;
    let acme = team_with_members("Acme", &ada, 9).await?;
    create_subscription(acme.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let pending_team = current_team_id(pending.id).await?;

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    assert_eq!(invitation_rows(acme.id).await?.len(), 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);
    let grace_path = path_of(&invitation_link(&mail, &grace.email));

    send_invitation(&app, &ada, &acme, &pending.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    assert_eq!(mail.queued::<TeamInvitation>().len(), 2);
    let pending_row = invitation_row(acme.id, &pending.email).await?;
    let pending_path = path_of(&invitation_link(&mail, &pending.email));

    accept_invitation(&app, &grace, &grace_path)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");
    assert_eq!(member_count(acme.id).await?, 10);
    assert_eq!(invitation_rows(acme.id).await?, vec![pending_row.clone()]);

    let response = send_invitation(&app, &ada, &acme, "new@example.com").await;
    response.assert_redirect_to(settings_url(&acme));
    assert_email_error(&response, "This team has reached its member limit.");
    assert_eq!(invitation_rows(acme.id).await?, vec![pending_row.clone()]);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 2);

    let response = accept_invitation(&app, &pending, &pending_path).await;
    response
        .assert_redirect_to(&pending_path)
        .assert_session_has("status", "This team has reached its member limit.");
    assert_eq!(member_count(acme.id).await?, 10);
    assert_eq!(invitation_rows(acme.id).await?, vec![pending_row]);
    assert_eq!(current_team_id(pending.id).await?, pending_team);
    assert_eq!(current_team_id(grace.id).await?, Some(acme.id));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn the_plan_member_limit_is_a_single_source(app: Application) -> laravel::Result<()> {
    let _section = app.config().section::<Plans>();
    let free = Plans::default_plan();
    let pro = Plans::plan_for_product_id("prod_pro_monthly").expect("the Pro plan");
    let business = Plans::plan_for_product_id("prod_business_monthly").expect("the Business plan");

    let free_json = serde_json::to_value(&free)?;
    let pro_json = serde_json::to_value(&pro)?;
    let business_json = serde_json::to_value(&business)?;
    let free_limit = free.limit(PlanLimit::Members);
    let pro_limit = pro.limit(PlanLimit::Members);
    let business_limit = business.limit(PlanLimit::Members);
    assert_eq!(serde_json::to_value(&free_limit)?, free_json["limits"]["members"]);
    assert_eq!(serde_json::to_value(&pro_limit)?, pro_json["limits"]["members"]);
    assert_eq!(
        serde_json::to_value(&business_limit)?,
        business_json["limits"]["members"]
    );
    assert!(matches!(business_limit, Limit::Unlimited));

    let ada = user_with_email("ada@example.com", "Ada").await?;

    let free_team = Team::factory().named("Free").owner(&ada).create().await?;
    let plan = plan_prop(&app, &ada, &free_team).await?;
    assert_eq!(plan, free_json);

    let pro_team = Team::factory().named("Pro").owner(&ada).create().await?;
    create_subscription(pro_team.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let plan = plan_prop(&app, &ada, &pro_team).await?;
    assert_eq!(plan, pro_json);

    let business_team = Team::factory().named("Business").owner(&ada).create().await?;
    create_subscription(business_team.id, "prod_business_monthly", SubscriptionStatus::Active).await?;
    let plan = plan_prop(&app, &ada, &business_team).await?;
    assert_eq!(plan, business_json);

    let mail = mail::fake();
    for (index, limit) in [free_limit, pro_limit].into_iter().enumerate() {
        let Limit::Limited(max) = limit else {
            continue;
        };

        let room = team_with_members(&format!("Room {index}"), &ada, max as usize - 1).await?;
        if index == 1 {
            create_subscription(room.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;
        }
        send_invitation(&app, &ada, &room, &format!("allowed-{index}@example.com"))
            .await
            .assert_redirect_to_route(team_settings::edit, &room)
            .assert_session_has("status", "The invitation has been sent.");
        assert_eq!(invitation_rows(room.id).await?.len(), 1);

        let queued_before = mail.queued::<TeamInvitation>().len();
        let full = team_with_members(&format!("Full {index}"), &ada, max as usize).await?;
        if index == 1 {
            create_subscription(full.id, "prod_pro_monthly", SubscriptionStatus::Active).await?;
        }
        let response = send_invitation(&app, &ada, &full, &format!("refused-{index}@example.com")).await;
        response.assert_redirect_to(settings_url(&full));
        assert_email_error(&response, "This team has reached its member limit.");
        assert!(invitation_rows(full.id).await?.is_empty());
        assert_eq!(mail.queued::<TeamInvitation>().len(), queued_before);
    }

    Ok(())
}
