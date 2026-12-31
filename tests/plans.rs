use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use app::config::plans::{Limit, PlanLimit, Plans};
use app::http::handlers::{team_dashboards, team_settings};
use app::http::middleware::{plan, team};
use app::mail::TeamInvitation;
use app::models::{Subscription, SubscriptionStatus, Team, TeamMembership, TeamRole, User};
use laravel::auth::Authenticate;
use laravel::db;
use laravel::mail;
use laravel::model::{create, joined, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const PASSWORD: &str = "Secret123";
const MEMBER_LIMIT_MESSAGE: &str = "This team has reached its member limit.";

fn plans_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("CREEM_PRODUCT_ID_PRO_MONTHLY", "prod_pro_monthly"),
            ("CREEM_PRODUCT_ID_PRO_YEARLY", "prod_pro_yearly"),
            ("CREEM_PRODUCT_ID_BUSINESS_MONTHLY", "prod_business_monthly"),
            ("CREEM_PRODUCT_ID_BUSINESS_YEARLY", "prod_business_yearly"),
        ])
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/test/plan-feature/{team}", plan_feature_api).middleware((
                    Authenticate,
                    team::member,
                    plan::feature("api_keys"),
                ));
                route
                    .get("/test/webhooks-feature/{team}", webhooks_feature_api)
                    .middleware((Authenticate, team::member, plan::feature("webhooks")));
            });
            routing.web(|route| {
                route.get("/test/plan-feature/{team}", plan_feature_web).middleware((
                    Authenticate,
                    team::member,
                    plan::feature("api_keys"),
                ));
            });
        })
        .create()
}

fn unique_team_name(base: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);

    format!("{base}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn handled_routes() -> &'static Mutex<Vec<(String, &'static str)>> {
    static HANDLED: OnceLock<Mutex<Vec<(String, &'static str)>>> = OnceLock::new();

    HANDLED.get_or_init(|| Mutex::new(Vec::new()))
}

fn record_handled(feature: &'static str, team: &Team) {
    handled_routes().lock().unwrap().push((team.name.clone(), feature));
}

fn handler_ran(feature: &'static str, team: &Team) -> bool {
    handled_routes()
        .lock()
        .unwrap()
        .iter()
        .any(|(name, ran_feature)| *ran_feature == feature && name == &team.name)
}

async fn plan_feature_api(team: Team) -> laravel::Result<Json<Value>> {
    record_handled("api_keys", &team);

    Ok(Json(json!({ "ok": true, "feature": "api_keys" })))
}

async fn webhooks_feature_api(team: Team) -> laravel::Result<Json<Value>> {
    record_handled("webhooks", &team);

    Ok(Json(json!({ "ok": true, "feature": "webhooks" })))
}

async fn plan_feature_web(team: Team) -> laravel::Result<Json<Value>> {
    record_handled("web:api_keys", &team);

    Ok(Json(json!({ "ok": true, "feature": "api_keys" })))
}

fn free_plan() -> Value {
    json!({ "name": "Free", "features": [], "limits": { "members": 3 } })
}

fn pro_plan() -> Value {
    json!({ "name": "Pro", "features": ["api_keys"], "limits": { "members": 10 } })
}

fn business_plan() -> Value {
    json!({ "name": "Business", "features": ["api_keys", "webhooks"], "limits": { "members": "unlimited" } })
}

fn dashboard_url(team: &Team) -> String {
    format!("/teams/{}/dashboard", team.id)
}

fn settings_url(team: &Team) -> String {
    format!("/teams/{}/settings", team.id)
}

fn invitations_url(team: &Team) -> String {
    format!("/teams/{}/invitations", team.id)
}

fn path_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);

    match rest.find('/') {
        Some(start) => rest[start..].to_owned(),
        None => "/".to_owned(),
    }
}

async fn user_with(email: &str) -> laravel::Result<User> {
    let email = email.to_owned();

    User::factory()
        .state(move |user, _| user.email(&email).password(PASSWORD))
        .create()
        .await
}

async fn subscribe(
    team: &Team,
    creem_subscription_id: &str,
    product_id: &str,
    status: SubscriptionStatus,
) -> laravel::Result<Subscription> {
    create!(Subscription {
        team_id: team.id,
        creem_subscription_id: creem_subscription_id,
        product_id: product_id,
        status: status,
    })
    .await
}

async fn team_with_members(owner: &User, name: &str, total_members: usize) -> laravel::Result<Team> {
    let team = Team::factory().named(name).owner(owner).create().await?;
    add_members(&team, total_members.saturating_sub(1)).await?;

    Ok(team)
}

async fn add_members(team: &Team, count: usize) -> laravel::Result<()> {
    for _ in 0..count {
        let member = User::factory().create().await?;
        team.users()
            .attach((&member, joined!(TeamMembership { role: TeamRole::Member })))
            .await?;
    }

    Ok(())
}

async fn member_count(team_id: u64) -> laravel::Result<u64> {
    let count: i64 = db::query!("SELECT COUNT(*) FROM team_user WHERE team_id = {team_id}")
        .scalar::<i64>()
        .await?
        .ok_or_else(|| laravel::Error::msg("team_user count returned no value"))?;

    Ok(count as u64)
}

async fn invitation_count(team_id: u64) -> laravel::Result<u64> {
    let count: i64 = db::query!("SELECT COUNT(*) FROM invitations WHERE team_id = {team_id}")
        .scalar::<i64>()
        .await?
        .ok_or_else(|| laravel::Error::msg("invitation count returned no value"))?;

    Ok(count as u64)
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct MemberRow {
    user_id: u64,
    current_team_id: Option<u64>,
}

async fn member_rows(team_id: u64) -> laravel::Result<Vec<MemberRow>> {
    db::query!(
        "SELECT tu.user_id, u.current_team_id FROM team_user tu \
         JOIN users u ON u.id = tu.user_id WHERE tu.team_id = {team_id} ORDER BY tu.user_id"
    )
    .select_as::<MemberRow>()
    .await
}

async fn current_team_id(user: &User) -> laravel::Result<Option<u64>> {
    Ok(User::find_or_fail(user.id).await?.current_team_id)
}

async fn send_invitation(app: &Application, owner: &User, team: &Team, email: &str) -> TestResponse {
    app.post(invitations_url(team))
        .acting_as(owner)
        .from(&settings_url(team))
        .form([("email", email)])
        .await
}

fn assert_plan_denied(response: &TestResponse) {
    response.assert_status(403).assert_json(json!({
        "success": false,
        "message": "E_PLAN_REQUIRED",
        "status": 403,
    }));
}

fn latest_invitation_path(mail: &laravel::mail::MailFake, address: &str) -> String {
    let queued = mail.queued::<TeamInvitation>();
    let sent = queued
        .iter()
        .rev()
        .find(|sent| sent.has_to(address))
        .unwrap_or_else(|| panic!("no TeamInvitation queued to `{address}`"));

    path_of(&sent.mailable().url)
}

#[laravel::test(app = plans_app)]
async fn a_team_without_a_subscription_shows_the_free_plan(app: Application) -> laravel::Result<()> {
    let ada = user_with("ada@example.com").await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    app.get(dashboard_url(&acme))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("plan", free_plan());

    // US1.1: a guest and a signed-in user with no current team get `plan: null`.
    app.get("/login").await.assert_inertia().equals("plan", Value::Null);

    let loner = user_with("loner@example.com").await?;
    let loner_id = loner.id as i64;
    db::query!("DELETE FROM team_user WHERE user_id = {loner_id}")
        .delete()
        .await?;
    db::query!("UPDATE users SET current_team_id = NULL WHERE id = {loner_id}")
        .statement()
        .await?;

    app.get("/settings/appearance")
        .acting_as(&loner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Appearance")
        .equals("plan", Value::Null);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn the_plan_follows_the_product_and_the_route_team(app: Application) -> laravel::Result<()> {
    let ada = user_with("ada@example.com").await?;
    let personal_team = current_team_id(&ada).await?;

    for (index, (product_id, expected)) in [
        ("prod_pro_monthly", pro_plan()),
        ("prod_pro_yearly", pro_plan()),
        ("prod_business_monthly", business_plan()),
        ("prod_business_yearly", business_plan()),
    ]
    .into_iter()
    .enumerate()
    {
        let team = Team::factory()
            .named(format!("Team {index}"))
            .owner(&ada)
            .create()
            .await?;
        subscribe(
            &team,
            &format!("sub_product_{index}"),
            product_id,
            SubscriptionStatus::Active,
        )
        .await?;

        app.get(dashboard_url(&team))
            .acting_as(&ada)
            .await
            .assert_ok()
            .assert_inertia()
            .component("Dashboard")
            .equals("plan", expected);
        assert_eq!(current_team_id(&ada).await?, personal_team);
    }

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn active_statuses_give_the_plan_and_other_statuses_give_free(app: Application) -> laravel::Result<()> {
    let ada = user_with("ada@example.com").await?;
    let team = Team::factory().named("Acme").owner(&ada).create().await?;
    let mut subscription = subscribe(&team, "sub_status", "prod_pro_monthly", SubscriptionStatus::Active).await?;

    for (status, expected) in [
        (SubscriptionStatus::Active, pro_plan()),
        (SubscriptionStatus::Trialing, pro_plan()),
        (SubscriptionStatus::Paid, pro_plan()),
        (SubscriptionStatus::ScheduledCancel, pro_plan()),
        (SubscriptionStatus::Paused, free_plan()),
        (SubscriptionStatus::Expired, free_plan()),
        (SubscriptionStatus::Canceled, free_plan()),
    ] {
        update!(subscription { status: status }).await?;

        app.get(dashboard_url(&team))
            .acting_as(&ada)
            .await
            .assert_ok()
            .assert_inertia()
            .component("Dashboard")
            .equals("plan", expected);
    }

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn the_newest_active_subscription_decides_the_plan(app: Application) -> laravel::Result<()> {
    let ada = user_with("ada@example.com").await?;
    let team = Team::factory().named("Acme").owner(&ada).create().await?;

    subscribe(&team, "sub_older_pro", "prod_pro_monthly", SubscriptionStatus::Active).await?;
    subscribe(
        &team,
        "sub_newer_canceled_business",
        "prod_business_monthly",
        SubscriptionStatus::Canceled,
    )
    .await?;

    app.get(dashboard_url(&team))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("plan", pro_plan());

    subscribe(
        &team,
        "sub_newer_active_business",
        "prod_business_monthly",
        SubscriptionStatus::Active,
    )
    .await?;

    app.get(dashboard_url(&team))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("plan", business_plan());

    // The newest active subscription by id wins over an older active one.
    subscribe(
        &team,
        "sub_newest_active_pro",
        "prod_pro_yearly",
        SubscriptionStatus::Active,
    )
    .await?;

    app.get(dashboard_url(&team))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("plan", pro_plan());

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_non_member_gets_404_without_the_team_plan(app: Application) -> laravel::Result<()> {
    let ada = user_with("ada@example.com").await?;
    let outsider = user_with("outsider@example.com").await?;

    let free = Team::factory().named("Free team").owner(&ada).create().await?;
    let active = Team::factory().named("Active team").owner(&ada).create().await?;
    subscribe(
        &active,
        "sub_active_outside",
        "prod_pro_monthly",
        SubscriptionStatus::Active,
    )
    .await?;
    let unknown = Team::factory().named("Unknown team").owner(&ada).create().await?;
    subscribe(
        &unknown,
        "sub_unknown_outside",
        "prod_unknown",
        SubscriptionStatus::Active,
    )
    .await?;

    for team in [&free, &active, &unknown] {
        let response = app.get(dashboard_url(team)).acting_as(&outsider).await;
        response
            .assert_not_found()
            .assert_inertia()
            .component("Error")
            .equals("error.status", 404)
            .equals("plan", Value::Null)
            .equals("current_team", Value::Null);
        assert!(
            !response.text().contains(&team.name),
            "the response exposes the team `{}`",
            team.name
        );
    }

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn an_unknown_or_empty_product_id_gives_free_without_an_error(app: Application) -> laravel::Result<()> {
    let ada = user_with("ada@example.com").await?;

    for (name, product_id, sub_id) in [
        ("Empty product", "", "sub_empty_product"),
        ("Unknown product", "prod_unknown", "sub_unknown_product"),
    ] {
        let team = Team::factory().named(name).owner(&ada).create().await?;
        subscribe(&team, sub_id, product_id, SubscriptionStatus::Active).await?;

        app.get(dashboard_url(&team))
            .acting_as(&ada)
            .await
            .assert_ok()
            .assert_inertia()
            .component("Dashboard")
            .equals("plan", free_plan());
    }

    let plans = app.config().section::<Plans>().clone();
    assert!(plans.plan_for_product_id("Pro").is_none());
    assert!(plans.plan_for_product_id("Business").is_none());
    assert!(plans.plan_for_product_id("api_keys").is_none());
    assert!(plans.plan_for_product_id("prod_pro_monthly").is_some());

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_plan_feature_allows_the_matching_plans(app: Application) -> laravel::Result<()> {
    let ada = user_with("ada@example.com").await?;
    let pro = Team::factory()
        .named(unique_team_name("Pro"))
        .owner(&ada)
        .create()
        .await?;
    subscribe(&pro, "sub_api_pro", "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let business = Team::factory()
        .named(unique_team_name("Business"))
        .owner(&ada)
        .create()
        .await?;
    subscribe(
        &business,
        "sub_api_business",
        "prod_business_monthly",
        SubscriptionStatus::Active,
    )
    .await?;

    app.get(format!("/api/test/plan-feature/{}", pro.id))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "feature": "api_keys" }));
    assert!(handler_ran("api_keys", &pro));

    app.get(format!("/api/test/plan-feature/{}", business.id))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "feature": "api_keys" }));
    assert!(handler_ran("api_keys", &business));

    app.get(format!("/api/test/webhooks-feature/{}", business.id))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "feature": "webhooks" }));
    assert!(handler_ran("webhooks", &business));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_plan_without_the_feature_gets_plan_required(app: Application) -> laravel::Result<()> {
    let ada = user_with("ada@example.com").await?;

    let free = Team::factory()
        .named(unique_team_name("Denied Free"))
        .owner(&ada)
        .create()
        .await?;
    let paused = Team::factory()
        .named(unique_team_name("Denied Paused"))
        .owner(&ada)
        .create()
        .await?;
    subscribe(
        &paused,
        "sub_denied_paused",
        "prod_pro_monthly",
        SubscriptionStatus::Paused,
    )
    .await?;
    let expired = Team::factory()
        .named(unique_team_name("Denied Expired"))
        .owner(&ada)
        .create()
        .await?;
    subscribe(
        &expired,
        "sub_denied_expired",
        "prod_pro_monthly",
        SubscriptionStatus::Expired,
    )
    .await?;
    let canceled = Team::factory()
        .named(unique_team_name("Denied Canceled"))
        .owner(&ada)
        .create()
        .await?;
    subscribe(
        &canceled,
        "sub_denied_canceled",
        "prod_pro_monthly",
        SubscriptionStatus::Canceled,
    )
    .await?;
    let unknown = Team::factory()
        .named(unique_team_name("Denied Unknown"))
        .owner(&ada)
        .create()
        .await?;
    subscribe(
        &unknown,
        "sub_denied_unknown",
        "prod_unknown",
        SubscriptionStatus::Active,
    )
    .await?;

    for team in [&free, &paused, &expired, &canceled, &unknown] {
        let response = app
            .get(format!("/api/test/plan-feature/{}", team.id))
            .acting_as(&ada)
            .await;
        assert_plan_denied(&response);
        assert!(!handler_ran("api_keys", team), "the handler ran for `{}`", team.name);
    }

    let pro = Team::factory()
        .named(unique_team_name("Denied Pro"))
        .owner(&ada)
        .create()
        .await?;
    subscribe(&pro, "sub_denied_pro", "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let response = app
        .get(format!("/api/test/webhooks-feature/{}", pro.id))
        .acting_as(&ada)
        .await;
    assert_plan_denied(&response);
    assert!(!handler_ran("webhooks", &pro), "the handler ran for Pro webhooks");

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn guests_and_non_members_are_refused_before_the_feature_check(app: Application) -> laravel::Result<()> {
    let ada = user_with("ada@example.com").await?;
    let outsider = user_with("outsider@example.com").await?;
    let pro = Team::factory()
        .named(unique_team_name("Before Feature"))
        .owner(&ada)
        .create()
        .await?;
    subscribe(
        &pro,
        "sub_before_feature",
        "prod_pro_monthly",
        SubscriptionStatus::Active,
    )
    .await?;

    let response = app
        .get(format!("/api/test/plan-feature/{}", pro.id))
        .acting_as(&outsider)
        .await;
    response
        .assert_not_found()
        .assert_json(json!({ "success": false, "message": "E_NOT_FOUND", "status": 404 }));
    assert!(!handler_ran("api_keys", &pro), "the handler ran for an outsider");

    for path in [
        format!("/api/test/plan-feature/{}", pro.id),
        format!("/api/test/webhooks-feature/{}", pro.id),
    ] {
        app.get(&path).await.assert_status(401).assert_json(json!({
            "success": false,
            "message": "E_UNAUTHENTICATED",
            "status": 401,
        }));
    }
    assert!(!handler_ran("api_keys", &pro), "the handler ran for a guest");
    assert!(!handler_ran("webhooks", &pro), "the handler ran for a guest");

    let free = Team::factory()
        .named(unique_team_name("Before Feature Free"))
        .owner(&ada)
        .create()
        .await?;
    app.get(format!("/test/plan-feature/{}", free.id))
        .acting_as(&ada)
        .await
        .assert_status(403)
        .assert_inertia()
        .component("Error")
        .equals("error.status", 403);
    assert!(!handler_ran("web:api_keys", &free), "the web handler ran for Free");

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_free_team_at_the_limit_can_be_invited_and_the_person_can_join(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with("ada@example.com").await?;
    let grace = user_with("grace@example.com").await?;
    let acme = team_with_members(&ada, "Acme", 2).await?;
    assert_eq!(member_count(acme.id).await?, 2);

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    assert_eq!(invitation_count(acme.id).await?, 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    let path = latest_invitation_path(&mail, &grace.email);
    app.post(format!("{path}/accept"))
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");
    assert_eq!(member_count(acme.id).await?, 3);
    assert_eq!(current_team_id(&grace).await?, Some(acme.id));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_business_team_has_unlimited_members(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let ada = user_with("ada@example.com").await?;
    let grace = user_with("grace@example.com").await?;
    let acme = team_with_members(&ada, "Acme", 4).await?;
    subscribe(
        &acme,
        "sub_business_members",
        "prod_business_monthly",
        SubscriptionStatus::Active,
    )
    .await?;

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let path = latest_invitation_path(&_mail, &grace.email);

    app.post(format!("{path}/accept"))
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");
    assert_eq!(member_count(acme.id).await?, 5);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_downgrade_keeps_members_but_refuses_new_invitations_and_acceptance(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with("ada@example.com").await?;
    let grace = user_with("grace@example.com").await?;
    let acme = team_with_members(&ada, "Acme", 4).await?;
    let mut subscription = subscribe(
        &acme,
        "sub_downgrade",
        "prod_business_monthly",
        SubscriptionStatus::Active,
    )
    .await?;

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let pending = latest_invitation_path(&mail, &grace.email);
    let rows_before = member_rows(acme.id).await?;
    let grace_team_before = current_team_id(&grace).await?;
    assert_eq!(rows_before.len(), 4);

    update!(subscription {
        status: SubscriptionStatus::Canceled
    })
    .await?;

    app.get(dashboard_url(&acme))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("plan", free_plan());
    assert_eq!(member_rows(acme.id).await?, rows_before);

    let new_email = "new@example.com";
    send_invitation(&app, &ada, &acme, new_email)
        .await
        .assert_redirect_to(settings_url(&acme))
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", MEMBER_LIMIT_MESSAGE)])
        .assert_session_has_input("email", new_email);
    assert_eq!(invitation_count(acme.id).await?, 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    app.post(format!("{pending}/accept"))
        .acting_as(&grace)
        .await
        .assert_redirect_to(&pending)
        .assert_session_has("status", MEMBER_LIMIT_MESSAGE);
    assert_eq!(member_rows(acme.id).await?, rows_before);
    assert_eq!(invitation_count(acme.id).await?, 1);
    assert_eq!(current_team_id(&grace).await?, grace_team_before);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_free_team_at_the_limit_refuses_an_invitation(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with("ada@example.com").await?;
    let full = team_with_members(&ada, "Full", 3).await?;
    assert_eq!(member_count(full.id).await?, 3);

    let email = "new@example.com";
    send_invitation(&app, &ada, &full, email)
        .await
        .assert_redirect_to(settings_url(&full))
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", MEMBER_LIMIT_MESSAGE)])
        .assert_session_has_input("email", email);
    assert_eq!(invitation_count(full.id).await?, 0);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 0);

    let room = team_with_members(&ada, "Room", 2).await?;
    send_invitation(&app, &ada, &room, "room@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &room)
        .assert_session_has("status", "The invitation has been sent.");
    assert_eq!(invitation_count(room.id).await?, 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn an_invitation_is_refused_when_the_team_becomes_full_and_works_after_upgrade(
    app: Application,
) -> laravel::Result<()> {
    let _mail = mail::fake();
    let ada = user_with("ada@example.com").await?;
    let grace = user_with("grace@example.com").await?;
    let acme = team_with_members(&ada, "Acme", 2).await?;

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let path = latest_invitation_path(&_mail, &grace.email);
    let grace_team_before = current_team_id(&grace).await?;

    add_members(&acme, 1).await?;
    assert_eq!(member_count(acme.id).await?, 3);

    app.post(format!("{path}/accept"))
        .acting_as(&grace)
        .await
        .assert_redirect_to(&path)
        .assert_session_has("status", MEMBER_LIMIT_MESSAGE);
    assert_eq!(member_count(acme.id).await?, 3);
    assert_eq!(invitation_count(acme.id).await?, 1);
    assert_eq!(current_team_id(&grace).await?, grace_team_before);

    subscribe(
        &acme,
        "sub_upgrade_room",
        "prod_business_monthly",
        SubscriptionStatus::Active,
    )
    .await?;
    app.post(format!("{path}/accept"))
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");
    assert_eq!(member_count(acme.id).await?, 4);
    assert_eq!(invitation_count(acme.id).await?, 0);
    assert_eq!(current_team_id(&grace).await?, Some(acme.id));

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn the_existing_member_and_duplicate_checks_come_before_the_limit(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with("ada@example.com").await?;
    let member = user_with("member@example.com").await?;
    let invitee = user_with("invitee@example.com").await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&member)
        .create()
        .await?;

    send_invitation(&app, &ada, &acme, &invitee.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    add_members(&acme, 1).await?;
    assert_eq!(member_count(acme.id).await?, 3);
    assert_eq!(invitation_count(acme.id).await?, 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    send_invitation(&app, &ada, &acme, &invitee.email)
        .await
        .assert_redirect_to(settings_url(&acme))
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "An invitation has already been sent to this email address.")]);
    send_invitation(&app, &ada, &acme, &member.email)
        .await
        .assert_redirect_to(settings_url(&acme))
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "This person is already a member of this team.")]);

    assert_eq!(invitation_count(acme.id).await?, 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_pro_team_allows_ten_members_and_refuses_the_eleventh(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with("ada@example.com").await?;
    let grace = user_with("grace@example.com").await?;

    // US3.8: a Pro team with 9 members can invite and accept one more.
    let acme = team_with_members(&ada, "Acme", 9).await?;
    subscribe(&acme, "sub_pro_nine", "prod_pro_monthly", SubscriptionStatus::Active).await?;
    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    assert_eq!(invitation_count(acme.id).await?, 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);
    let path = latest_invitation_path(&mail, &grace.email);

    app.post(format!("{path}/accept"))
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");
    assert_eq!(member_count(acme.id).await?, 10);

    // US3.9: a Pro team with 10 members refuses a new invitation.
    let beta = team_with_members(&ada, "Beta", 10).await?;
    subscribe(&beta, "sub_pro_ten", "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let new_email = "new@example.com";
    send_invitation(&app, &ada, &beta, new_email)
        .await
        .assert_redirect_to(settings_url(&beta))
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", MEMBER_LIMIT_MESSAGE)]);
    assert_eq!(invitation_count(beta.id).await?, 0);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn a_pro_team_at_the_limit_cannot_accept_a_pending_invitation(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with("ada@example.com").await?;
    let grace = user_with("grace@example.com").await?;
    let acme = team_with_members(&ada, "Acme", 9).await?;
    subscribe(&acme, "sub_pro_pending", "prod_pro_monthly", SubscriptionStatus::Active).await?;

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let path = latest_invitation_path(&mail, &grace.email);
    let grace_team_before = current_team_id(&grace).await?;

    add_members(&acme, 1).await?;
    assert_eq!(member_count(acme.id).await?, 10);

    app.post(format!("{path}/accept"))
        .acting_as(&grace)
        .await
        .assert_redirect_to(&path)
        .assert_session_has("status", MEMBER_LIMIT_MESSAGE);
    assert_eq!(member_count(acme.id).await?, 10);
    assert_eq!(invitation_count(acme.id).await?, 1);
    assert_eq!(current_team_id(&grace).await?, grace_team_before);

    Ok(())
}

#[laravel::test(app = plans_app)]
async fn the_plan_member_limit_is_a_single_source(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = user_with("ada@example.com").await?;
    let catalog = app.config().section::<Plans>().clone();

    let catalog_plans = [
        ("Free", Plans::default_plan(), None),
        (
            "Pro",
            catalog
                .plan_for_product_id("prod_pro_monthly")
                .ok_or_else(|| laravel::Error::msg("the Pro plan is in the catalog"))?,
            Some(("prod_pro_monthly", "sub_catalog_pro")),
        ),
        (
            "Business",
            catalog
                .plan_for_product_id("prod_business_monthly")
                .ok_or_else(|| laravel::Error::msg("the Business plan is in the catalog"))?,
            Some(("prod_business_monthly", "sub_catalog_business")),
        ),
    ];

    for (name, plan, subscription) in &catalog_plans {
        let team = Team::factory().named(*name).owner(&ada).create().await?;
        if let Some((product_id, sub_id)) = subscription {
            subscribe(&team, sub_id, product_id, SubscriptionStatus::Active).await?;
        }

        let expected = serde_json::to_value(plan.limit(PlanLimit::Members))?;
        app.get(dashboard_url(&team))
            .acting_as(&ada)
            .await
            .assert_ok()
            .assert_inertia()
            .component("Dashboard")
            .equals("plan.limits.members", expected);
    }

    // The invitation boundary uses the same catalog limit, without a literal in this test.
    for (index, (name, plan, subscription)) in catalog_plans.iter().enumerate() {
        let Limit::Limited(max) = plan.limit(PlanLimit::Members) else {
            continue;
        };
        let max = max as usize;

        let roomed = team_with_members(&ada, &format!("{name} room"), max - 1).await?;
        if let Some((product_id, sub_id)) = subscription {
            subscribe(
                &roomed,
                &format!("{sub_id}_room_{index}"),
                product_id,
                SubscriptionStatus::Active,
            )
            .await?;
        }
        assert_eq!(member_count(roomed.id).await?, (max - 1) as u64);
        let allowed_email = format!("allowed-{index}@example.com");
        send_invitation(&app, &ada, &roomed, &allowed_email)
            .await
            .assert_redirect_to_route(team_settings::edit, &roomed)
            .assert_session_has("status", "The invitation has been sent.");
        assert_eq!(invitation_count(roomed.id).await?, 1);

        let full = team_with_members(&ada, &format!("{name} full"), max).await?;
        if let Some((product_id, sub_id)) = subscription {
            subscribe(
                &full,
                &format!("{sub_id}_full_{index}"),
                product_id,
                SubscriptionStatus::Active,
            )
            .await?;
        }
        assert_eq!(member_count(full.id).await?, max as u64);
        let refused_email = format!("refused-{index}@example.com");
        send_invitation(&app, &ada, &full, &refused_email)
            .await
            .assert_redirect_to(settings_url(&full))
            .assert_invalid(&["email"])
            .assert_invalid_messages(&[("email", MEMBER_LIMIT_MESSAGE)]);
        assert_eq!(invitation_count(full.id).await?, 0);
    }

    assert!(mail.queued::<TeamInvitation>().len() >= 2);

    Ok(())
}
