use std::fs;
use std::path::Path;

use app::events::billing::SubscriptionChanged;
use app::models::{Subscription, SubscriptionStatus, Team, User};
use laravel::event;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const WEBHOOK_PATH: &str = "/api/billing/webhook";
const WEBHOOK_SECRET: &str = "secret_default";

fn billing_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("CREEM_WEBHOOK_SECRET", WEBHOOK_SECRET),
            ("CREEM_WEBHOOK_PATH", WEBHOOK_PATH),
            ("CREEM_PRODUCT_ID_PRO_MONTHLY", "prod_pro_monthly"),
            ("CREEM_PRODUCT_ID_PRO_YEARLY", "prod_pro_yearly"),
            ("CREEM_PRODUCT_ID_BUSINESS_MONTHLY", "prod_business_monthly"),
            ("CREEM_PRODUCT_ID_BUSINESS_YEARLY", "prod_business_yearly"),
        ])
        .create()
}

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").email("ada@example.com"))
        .create()
        .await
}

async fn acme_for(owner: &User) -> laravel::Result<Team> {
    Team::factory().named("Acme").owner(owner).create().await
}

async fn create_subscription(
    team_id: u64,
    creem_subscription_id: &str,
    product_id: &str,
    status: SubscriptionStatus,
) -> laravel::Result<Subscription> {
    create!(Subscription {
        team_id: team_id,
        creem_subscription_id: creem_subscription_id,
        product_id: product_id,
        status: status,
    })
    .await
}

async fn create_tracked_subscription(
    team_id: u64,
    creem_subscription_id: &str,
    product_id: &str,
    status: SubscriptionStatus,
    last_event_id: &str,
    last_event_at: i64,
) -> laravel::Result<Subscription> {
    create!(Subscription {
        team_id: team_id,
        creem_subscription_id: creem_subscription_id,
        product_id: product_id,
        status: status,
        last_event_id: Some(last_event_id.to_owned()),
        last_event_at: Some(last_event_at),
    })
    .await
}

async fn subscription_rows() -> laravel::Result<Vec<Subscription>> {
    Subscription::query().order_by(Subscription::id.asc()).get().await
}

fn subscription_body(event_id: &str, event_type: &str, created_at: i64, object: Value) -> Value {
    json!({
        "id": event_id,
        "eventType": event_type,
        "created_at": created_at,
        "object": object,
    })
}

fn subscription_object(subscription_id: &str, product: Value, status: &str, team_id: Value) -> Value {
    json!({
        "id": subscription_id,
        "product": product,
        "status": status,
        "metadata": { "team_id": team_id },
    })
}

async fn post_signed(app: &Application, body: &Value) -> TestResponse {
    let bytes = serde_json::to_vec(body).expect("the webhook payload serializes");
    let signature = laravel_creem::sign_creem_webhook(WEBHOOK_SECRET, &bytes);

    app.post(WEBHOOK_PATH)
        .header("content-type", "application/json")
        .header("creem-signature", signature)
        .body(bytes)
        .await
}

fn assert_processed(response: &TestResponse) {
    response.assert_ok();
    assert_eq!(response.text(), "{\"message\":\"Webhook processed\"}");
}

fn pro_plan() -> Value {
    json!({ "name": "Pro", "features": ["api_keys"], "limits": { "members": 10 } })
}

fn business_plan() -> Value {
    json!({ "name": "Business", "features": ["api_keys", "webhooks"], "limits": { "members": "unlimited" } })
}

fn free_plan_name() -> &'static str {
    "Free"
}

async fn plan_prop(app: &Application, user: &User, team: &Team) -> laravel::Result<Value> {
    let response = app.get(format!("/teams/{}/dashboard", team.id)).acting_as(user).await;
    response.assert_ok();
    let page = response.assert_inertia();

    page.prop("plan")
        .cloned()
        .ok_or_else(|| laravel::Error::msg("the page has no plan prop"))
}

#[laravel::test(app = billing_app)]
async fn an_active_event_inserts_the_team_subscription_and_gives_the_pro_plan(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let body = subscription_body(
        "evt_active_1",
        "subscription.active",
        1_700_000_000_000,
        subscription_object("sub_1", json!("prod_pro_monthly"), "active", json!(acme.id.to_string())),
    );
    let response = post_signed(&app, &body).await;
    assert_processed(&response);
    response.assert_header("content-type", "application/json");

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.team_id, acme.id);
    assert_eq!(row.creem_subscription_id, "sub_1");
    assert_eq!(row.product_id, "prod_pro_monthly");
    assert_eq!(row.status, SubscriptionStatus::Active);
    assert_eq!(row.last_event_id.as_deref(), Some("evt_active_1"));
    assert_eq!(row.last_event_at, Some(1_700_000_000_000));

    let dispatched = events.dispatched::<SubscriptionChanged>();
    assert_eq!(dispatched.len(), 1);
    let changed = &dispatched[0];
    assert_eq!(changed.team_id, acme.id);
    assert_eq!(changed.subscription_id, row.id);
    assert_eq!(changed.creem_subscription_id, "sub_1");
    assert_eq!(changed.product_id, "prod_pro_monthly");
    assert_eq!(changed.status, SubscriptionStatus::Active);
    assert_eq!(changed.previous_status, None);
    assert_eq!(changed.previous_product_id, None);

    assert_eq!(plan_prop(&app, &ada, &acme).await?, pro_plan());

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn subscription_status_events_update_the_row_and_access(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_subscription(acme.id, "sub_1", "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let steps = [
        ("subscription.trialing", SubscriptionStatus::Trialing, true),
        ("subscription.paid", SubscriptionStatus::Paid, true),
        (
            "subscription.scheduled_cancel",
            SubscriptionStatus::ScheduledCancel,
            true,
        ),
        ("subscription.paused", SubscriptionStatus::Paused, false),
        ("subscription.expired", SubscriptionStatus::Expired, false),
        ("subscription.canceled", SubscriptionStatus::Canceled, false),
        ("subscription.past_due", SubscriptionStatus::PastDue, false),
        ("subscription.unpaid", SubscriptionStatus::Unpaid, false),
    ];
    let mut previous = SubscriptionStatus::Active;

    for (index, (event_type, status, active)) in steps.into_iter().enumerate() {
        let created_at = 1_700_000_000_000 + index as i64 * 1000;
        let event_id = format!("evt_status_{index}");
        let object_status = event_type
            .strip_prefix("subscription.")
            .expect("a subscription event type");
        let body = subscription_body(
            &event_id,
            event_type,
            created_at,
            subscription_object(
                "sub_1",
                json!("prod_pro_monthly"),
                object_status,
                json!(acme.id.to_string()),
            ),
        );

        let response = post_signed(&app, &body).await;
        assert_processed(&response);

        let rows = subscription_rows().await?;
        assert_eq!(rows.len(), 1, "event {event_type}");
        let row = &rows[0];
        assert_eq!(row.status, status, "event {event_type}");
        assert_eq!(
            row.last_event_id.as_deref(),
            Some(event_id.as_str()),
            "event {event_type}"
        );
        assert_eq!(row.last_event_at, Some(created_at), "event {event_type}");

        let plan = plan_prop(&app, &ada, &acme).await?;
        assert_eq!(
            plan["name"],
            if active { "Pro" } else { free_plan_name() },
            "event {event_type}"
        );

        let dispatched = events.dispatched::<SubscriptionChanged>();
        assert_eq!(dispatched.len(), index + 1, "event {event_type}");
        let changed = &dispatched[index];
        assert_eq!(changed.team_id, acme.id, "event {event_type}");
        assert_eq!(changed.subscription_id, row.id, "event {event_type}");
        assert_eq!(changed.status, status, "event {event_type}");
        assert_eq!(changed.previous_status, Some(previous), "event {event_type}");

        if event_type == "subscription.expired" {
            assert!(
                Subscription::active_for_team(acme.id).await?.is_none(),
                "the team keeps access after subscription.expired"
            );
        }

        previous = status;
    }

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn subscription_update_and_updated_use_the_object_status_and_product(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_subscription(acme.id, "sub_1", "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let update = subscription_body(
        "evt_update_1",
        "subscription.update",
        1_700_000_000_000,
        subscription_object(
            "sub_1",
            json!({ "id": "prod_business_monthly" }),
            "active",
            json!(acme.id.to_string()),
        ),
    );
    assert_processed(&post_signed(&app, &update).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.product_id, "prod_business_monthly");
    assert_eq!(row.status, SubscriptionStatus::Active);
    assert_eq!(plan_prop(&app, &ada, &acme).await?, business_plan());
    let dispatched = events.dispatched::<SubscriptionChanged>();
    assert_eq!(dispatched.len(), 1);
    let changed = &dispatched[0];
    assert_eq!(changed.product_id, "prod_business_monthly");
    assert_eq!(changed.previous_product_id.as_deref(), Some("prod_pro_monthly"));
    assert_eq!(changed.status, SubscriptionStatus::Active);
    assert_eq!(changed.previous_status, Some(SubscriptionStatus::Active));
    assert_eq!(changed.subscription_id, row.id);

    let updated = subscription_body(
        "evt_update_2",
        "subscription.updated",
        1_700_000_001_000,
        subscription_object(
            "sub_1",
            json!("prod_pro_yearly"),
            "trialing",
            json!(acme.id.to_string()),
        ),
    );
    assert_processed(&post_signed(&app, &updated).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.product_id, "prod_pro_yearly");
    assert_eq!(row.status, SubscriptionStatus::Trialing);
    assert_eq!(plan_prop(&app, &ada, &acme).await?, pro_plan());
    let dispatched = events.dispatched::<SubscriptionChanged>();
    assert_eq!(dispatched.len(), 2);
    let changed = &dispatched[1];
    assert_eq!(changed.product_id, "prod_pro_yearly");
    assert_eq!(changed.previous_product_id.as_deref(), Some("prod_business_monthly"));
    assert_eq!(changed.status, SubscriptionStatus::Trialing);
    assert_eq!(changed.previous_status, Some(SubscriptionStatus::Active));
    assert_eq!(changed.subscription_id, row.id);

    // A second scenario: an update with no object.product keeps the current product id.
    drop(events);
    let events = event::fake().only::<SubscriptionChanged>();
    let acme2 = Team::factory().named("Acme Two").owner(&ada).create().await?;
    create_subscription(acme2.id, "sub_2", "prod_pro_monthly", SubscriptionStatus::Active).await?;

    let paused = subscription_body(
        "evt_pause_1",
        "subscription.update",
        1_700_000_002_000,
        json!({
            "id": "sub_2",
            "status": "paused",
            "metadata": { "team_id": acme2.id.to_string() },
        }),
    );
    assert_processed(&post_signed(&app, &paused).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 2);
    let row = rows
        .iter()
        .find(|row| row.creem_subscription_id == "sub_2")
        .expect("the sub_2 row");
    assert_eq!(row.status, SubscriptionStatus::Paused);
    assert_eq!(row.product_id, "prod_pro_monthly");
    assert_eq!(plan_prop(&app, &ada, &acme2).await?["name"], free_plan_name());

    let dispatched = events.dispatched::<SubscriptionChanged>();
    assert_eq!(dispatched.len(), 1);
    let changed = &dispatched[0];
    assert_eq!(changed.product_id, "prod_pro_monthly");
    assert_eq!(changed.previous_product_id.as_deref(), Some("prod_pro_monthly"));
    assert_eq!(changed.status, SubscriptionStatus::Paused);
    assert_eq!(changed.previous_status, Some(SubscriptionStatus::Active));
    assert_eq!(changed.team_id, acme2.id);
    assert_eq!(changed.subscription_id, row.id);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn an_existing_subscription_keeps_its_team_when_metadata_points_elsewhere(
    app: Application,
) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_subscription(acme.id, "sub_1", "prod_pro_monthly", SubscriptionStatus::Active).await?;
    let other = User::factory().create().await?;
    let beta = Team::factory().named("Beta").owner(&other).create().await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let body = subscription_body(
        "evt_paused_1",
        "subscription.paused",
        2_000,
        subscription_object("sub_1", json!("prod_pro_monthly"), "paused", json!(beta.id.to_string())),
    );
    assert_processed(&post_signed(&app, &body).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.team_id, acme.id);
    assert_eq!(row.status, SubscriptionStatus::Paused);
    assert!(
        rows.iter().all(|row| row.team_id != beta.id),
        "a subscription row was created for Beta"
    );

    let dispatched = events.dispatched::<SubscriptionChanged>();
    assert_eq!(dispatched.len(), 1);
    assert_eq!(dispatched[0].team_id, acme.id);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_subscription_event_without_a_team_id_is_ignored(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let cases = [
        (
            "evt_no_metadata",
            json!({ "id": "sub_1", "product": "prod_pro_monthly", "status": "active" }),
        ),
        (
            "evt_no_team_id",
            json!({
                "id": "sub_1",
                "product": "prod_pro_monthly",
                "status": "active",
                "metadata": {},
            }),
        ),
        (
            "evt_bad_team_id",
            json!({
                "id": "sub_1",
                "product": "prod_pro_monthly",
                "status": "active",
                "metadata": { "team_id": "abc" },
            }),
        ),
        (
            "evt_unknown_team",
            json!({
                "id": "sub_1",
                "product": "prod_pro_monthly",
                "status": "active",
                "metadata": { "team_id": "999999999999" },
            }),
        ),
    ];

    for (index, (event_id, object)) in cases.into_iter().enumerate() {
        let body = subscription_body(
            event_id,
            "subscription.active",
            1_700_000_000_000 + index as i64,
            object,
        );
        assert_processed(&post_signed(&app, &body).await);
    }

    assert!(
        subscription_rows().await?.is_empty(),
        "an ignored event added a subscription row"
    );
    events.assert_not_dispatched::<SubscriptionChanged>();
    let _ = acme;

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_subscription_event_without_a_subscription_or_product_id_is_ignored(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    let team_id = acme.id.to_string();
    let events = event::fake().only::<SubscriptionChanged>();

    let bodies = [
        json!({
            "id": "evt_no_object",
            "eventType": "subscription.active",
            "created_at": 1_700_000_000_000i64,
        }),
        json!({
            "id": "evt_non_object",
            "eventType": "subscription.active",
            "created_at": 1_700_000_001_000i64,
            "object": "not-an-object",
        }),
        subscription_body(
            "evt_empty_subscription_id",
            "subscription.active",
            1_700_000_002_000,
            subscription_object("", json!("prod_pro_monthly"), "active", json!(team_id)),
        ),
        subscription_body(
            "evt_missing_subscription_id",
            "subscription.active",
            1_700_000_002_500,
            json!({
                "product": "prod_pro_monthly",
                "status": "active",
                "metadata": { "team_id": team_id },
            }),
        ),
        subscription_body(
            "evt_missing_product",
            "subscription.active",
            1_700_000_003_000,
            json!({
                "id": "sub_1",
                "status": "active",
                "metadata": { "team_id": team_id },
            }),
        ),
        subscription_body(
            "evt_empty_product_id",
            "subscription.active",
            1_700_000_004_000,
            subscription_object("sub_1", json!({ "id": "" }), "active", json!(team_id)),
        ),
    ];

    for body in &bodies {
        assert_processed(&post_signed(&app, body).await);
    }

    assert!(
        subscription_rows().await?.is_empty(),
        "an ignored event added a subscription row"
    );
    events.assert_not_dispatched::<SubscriptionChanged>();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn an_update_event_with_an_unknown_status_is_ignored(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_tracked_subscription(
        acme.id,
        "sub_1",
        "prod_pro_monthly",
        SubscriptionStatus::Active,
        "evt_before",
        1_000,
    )
    .await?;
    let team_id = acme.id.to_string();
    let events = event::fake().only::<SubscriptionChanged>();

    let mut missing_status = subscription_object("sub_1", json!("prod_pro_monthly"), "active", json!(team_id));
    missing_status
        .as_object_mut()
        .expect("the object is a map")
        .remove("status");

    let bodies = [
        subscription_body("evt_status_missing", "subscription.update", 2_000, missing_status),
        subscription_body(
            "evt_status_number",
            "subscription.update",
            2_001,
            json!({
                "id": "sub_1",
                "product": "prod_pro_monthly",
                "status": 123,
                "metadata": { "team_id": team_id },
            }),
        ),
        subscription_body(
            "evt_status_empty",
            "subscription.update",
            2_002,
            subscription_object("sub_1", json!("prod_pro_monthly"), "", json!(team_id)),
        ),
        subscription_body(
            "evt_status_incomplete",
            "subscription.update",
            2_003,
            subscription_object("sub_1", json!("prod_pro_monthly"), "incomplete", json!(team_id)),
        ),
        subscription_body(
            "evt_status_future",
            "subscription.update",
            2_004,
            subscription_object("sub_1", json!("prod_pro_monthly"), "future_status", json!(team_id)),
        ),
    ];

    for body in &bodies {
        assert_processed(&post_signed(&app, body).await);
    }

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.status, SubscriptionStatus::Active);
    assert_eq!(row.last_event_id.as_deref(), Some("evt_before"));
    assert_eq!(row.last_event_at, Some(1_000));
    events.assert_not_dispatched::<SubscriptionChanged>();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_missing_or_wrong_signature_changes_nothing(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_tracked_subscription(
        acme.id,
        "sub_1",
        "prod_pro_monthly",
        SubscriptionStatus::Active,
        "evt_before",
        1_000,
    )
    .await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let body = subscription_body(
        "evt_unsigned",
        "subscription.active",
        2_000,
        subscription_object("sub_1", json!("prod_pro_monthly"), "active", json!(acme.id.to_string())),
    );
    let bytes = serde_json::to_vec(&body).expect("the webhook payload serializes");

    app.post(WEBHOOK_PATH)
        .header("content-type", "application/json")
        .body(bytes.clone())
        .await
        .assert_status(401);

    app.post(WEBHOOK_PATH)
        .header("content-type", "application/json")
        .header("creem-signature", "0".repeat(64))
        .body(bytes)
        .await
        .assert_status(403);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.status, SubscriptionStatus::Active);
    assert_eq!(row.last_event_id.as_deref(), Some("evt_before"));
    assert_eq!(row.last_event_at, Some(1_000));
    events.assert_not_dispatched::<SubscriptionChanged>();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_failed_subscription_write_returns_500(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let product_id = "p".repeat(300);
    let body = subscription_body(
        "evt_failed",
        "subscription.active",
        1_700_000_000_000,
        subscription_object("sub_1", json!(product_id), "active", json!(acme.id.to_string())),
    );
    post_signed(&app, &body).await.assert_status(500);

    assert!(
        subscription_rows().await?.is_empty(),
        "the failed write added a subscription row"
    );
    events.assert_not_dispatched::<SubscriptionChanged>();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_repeated_event_gives_one_row_and_one_app_event(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let body = subscription_body(
        "evt_dup",
        "subscription.active",
        1_700_000_000_000,
        subscription_object("sub_1", json!("prod_pro_monthly"), "active", json!(acme.id.to_string())),
    );
    assert_processed(&post_signed(&app, &body).await);
    assert_processed(&post_signed(&app, &body).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.creem_subscription_id, "sub_1");
    assert_eq!(row.status, SubscriptionStatus::Active);
    assert_eq!(row.last_event_id.as_deref(), Some("evt_dup"));
    assert_eq!(row.last_event_at, Some(1_700_000_000_000));
    assert_eq!(events.dispatched::<SubscriptionChanged>().len(), 1);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn an_older_event_does_not_replace_a_newer_state(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_tracked_subscription(
        acme.id,
        "sub_1",
        "prod_pro_monthly",
        SubscriptionStatus::Expired,
        "evt_new",
        2_000,
    )
    .await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let body = subscription_body(
        "evt_old",
        "subscription.active",
        1_000,
        subscription_object("sub_1", json!("prod_pro_monthly"), "active", json!(acme.id.to_string())),
    );
    assert_processed(&post_signed(&app, &body).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.status, SubscriptionStatus::Expired);
    assert_eq!(row.product_id, "prod_pro_monthly");
    assert_eq!(row.last_event_id.as_deref(), Some("evt_new"));
    assert_eq!(row.last_event_at, Some(2_000));
    assert_eq!(plan_prop(&app, &ada, &acme).await?["name"], free_plan_name());
    events.assert_not_dispatched::<SubscriptionChanged>();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_newer_event_replaces_an_older_state(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_tracked_subscription(
        acme.id,
        "sub_1",
        "prod_pro_monthly",
        SubscriptionStatus::Active,
        "evt_old",
        1_000,
    )
    .await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let body = subscription_body(
        "evt_new",
        "subscription.paused",
        2_000,
        subscription_object("sub_1", json!("prod_pro_monthly"), "paused", json!(acme.id.to_string())),
    );
    assert_processed(&post_signed(&app, &body).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.status, SubscriptionStatus::Paused);
    assert_eq!(row.last_event_id.as_deref(), Some("evt_new"));
    assert_eq!(row.last_event_at, Some(2_000));
    let dispatched = events.dispatched::<SubscriptionChanged>();
    assert_eq!(dispatched.len(), 1);
    assert_eq!(dispatched[0].previous_status, Some(SubscriptionStatus::Active));
    assert_eq!(dispatched[0].status, SubscriptionStatus::Paused);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn events_with_the_same_timestamp_apply_in_event_id_order(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_tracked_subscription(
        acme.id,
        "sub_1",
        "prod_pro_monthly",
        SubscriptionStatus::Paused,
        "evt_b",
        2_000,
    )
    .await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let earlier_id = subscription_body(
        "evt_a",
        "subscription.expired",
        2_000,
        subscription_object(
            "sub_1",
            json!("prod_pro_monthly"),
            "expired",
            json!(acme.id.to_string()),
        ),
    );
    assert_processed(&post_signed(&app, &earlier_id).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.status, SubscriptionStatus::Paused);
    assert_eq!(row.last_event_id.as_deref(), Some("evt_b"));
    assert_eq!(row.last_event_at, Some(2_000));
    events.assert_not_dispatched::<SubscriptionChanged>();

    let later_id = subscription_body(
        "evt_c",
        "subscription.expired",
        2_000,
        subscription_object(
            "sub_1",
            json!("prod_pro_monthly"),
            "expired",
            json!(acme.id.to_string()),
        ),
    );
    assert_processed(&post_signed(&app, &later_id).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.status, SubscriptionStatus::Expired);
    assert_eq!(row.last_event_id.as_deref(), Some("evt_c"));
    assert_eq!(row.last_event_at, Some(2_000));
    let dispatched = events.dispatched::<SubscriptionChanged>();
    assert_eq!(dispatched.len(), 1);
    assert_eq!(dispatched[0].previous_status, Some(SubscriptionStatus::Paused));
    assert_eq!(dispatched[0].status, SubscriptionStatus::Expired);

    let same_id = subscription_body(
        "evt_c",
        "subscription.active",
        2_000,
        subscription_object("sub_1", json!("prod_pro_monthly"), "active", json!(acme.id.to_string())),
    );
    assert_processed(&post_signed(&app, &same_id).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.status, SubscriptionStatus::Expired);
    assert_eq!(row.last_event_id.as_deref(), Some("evt_c"));
    assert_eq!(row.last_event_at, Some(2_000));
    assert_eq!(events.dispatched::<SubscriptionChanged>().len(), 1);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn refund_created_logs_and_changes_nothing(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_tracked_subscription(
        acme.id,
        "sub_1",
        "prod_pro_monthly",
        SubscriptionStatus::Active,
        "evt_before",
        1_000,
    )
    .await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let body = json!({
        "id": "evt_refund_1",
        "eventType": "refund.created",
        "created_at": 1_700_000_000_000i64,
        "object": {
            "id": "ref_1",
            "subscription": "sub_1",
            "customer": { "email": "secret@example.com" },
            "marker": "payload_sentinel_xyz",
        },
    });
    assert_processed(&post_signed(&app, &body).await);

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.team_id, acme.id);
    assert_eq!(row.creem_subscription_id, "sub_1");
    assert_eq!(row.product_id, "prod_pro_monthly");
    assert_eq!(row.status, SubscriptionStatus::Active);
    assert_eq!(row.last_event_id.as_deref(), Some("evt_before"));
    assert_eq!(row.last_event_at, Some(1_000));
    events.assert_not_dispatched::<SubscriptionChanged>();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn events_without_a_listener_change_nothing(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = acme_for(&ada).await?;
    create_tracked_subscription(
        acme.id,
        "sub_1",
        "prod_pro_monthly",
        SubscriptionStatus::Active,
        "evt_before",
        1_000,
    )
    .await?;
    let events = event::fake().only::<SubscriptionChanged>();

    let cases = [
        (
            "subscription.created",
            json!({
                "id": "sub_1",
                "product": "prod_business_monthly",
                "status": "active",
                "metadata": { "team_id": acme.id.to_string() },
            }),
        ),
        ("checkout.completed", json!({ "id": "chk_1", "status": "completed" })),
        ("payment.failed", json!({ "id": "pay_1", "status": "failed" })),
        ("dispute.created", json!({ "id": "dis_1", "status": "open" })),
    ];

    for (index, (event_type, object)) in cases.into_iter().enumerate() {
        let body = subscription_body(
            &format!("evt_unlistened_{index}"),
            event_type,
            1_700_000_000_000 + index as i64 * 1000,
            object,
        );
        assert_processed(&post_signed(&app, &body).await);
    }

    let rows = subscription_rows().await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.status, SubscriptionStatus::Active);
    assert_eq!(row.product_id, "prod_pro_monthly");
    assert_eq!(row.last_event_id.as_deref(), Some("evt_before"));
    assert_eq!(row.last_event_at, Some(1_000));
    events.assert_not_dispatched::<SubscriptionChanged>();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_example_environment_files_set_the_billing_webhook_path(_app: Application) -> laravel::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));

    for file in [".env.example", ".env.production.example"] {
        let contents =
            fs::read_to_string(root.join(file)).unwrap_or_else(|error| panic!("could not read {file}: {error}"));
        assert!(
            contents
                .lines()
                .any(|line| line.trim() == "CREEM_WEBHOOK_PATH=/api/billing/webhook"),
            "{file} does not set CREEM_WEBHOOK_PATH=/api/billing/webhook"
        );
    }

    Ok(())
}
