mod common;

use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use laravel::Application;
use laravel::event::{self, Event, EventFake};
use laravel::routing::Router;
use laravel::testing::{MakesHttpRequests, TestResponse};
use laravel_creem::{
    CheckoutCompleted, CreemConfig, CreemProfile, DisputeCreated, GrantAccess, PaymentFailed, RefundCreated,
    RevokeAccess, SubscriptionActive, SubscriptionCanceled, SubscriptionCreated, SubscriptionExpired, SubscriptionPaid,
    SubscriptionPastDue, SubscriptionPaused, SubscriptionScheduledCancel, SubscriptionTrialing, SubscriptionUnpaid,
    SubscriptionUpdate, sign_creem_webhook, verify_creem_webhook,
};
use serde_json::{Value, json};

const SECRET: &str = "secret_default";
const PROCESSED_BODY: &str = r#"{"message":"Webhook processed"}"#;
const MISSING_EVENT_TYPE_BODY: &str = r#"{"message":"Event type missing"}"#;

fn app_with_envs(envs: &[(&str, &str)]) -> Application {
    common::configure().with_envs(envs.iter().copied()).create()
}

fn default_app() -> Application {
    app_with_envs(&[("CREEM_WEBHOOK_SECRET", SECRET)])
}

fn configured_path_app() -> Application {
    common::configure()
        .with_envs([("CREEM_WEBHOOK_SECRET", SECRET)])
        .with_config(|config, _| {
            config.section_mut::<CreemConfig>().webhook_path = "/hooks/creem".to_owned();
        })
        .create()
}

fn multi_profile_app() -> Application {
    common::configure()
        .with_envs([("CREEM_WEBHOOK_SECRET", SECRET)])
        .with_config(|config, _| {
            config.section_mut::<CreemConfig>().profiles.insert(
                "product_a".to_owned(),
                CreemProfile {
                    api_key: None,
                    test_mode: true,
                    webhook_secret: Some("secret_product_a".to_owned()),
                },
            );
        })
        .with_routing(|routing, _| {
            routing.routes(|route: &mut Router| {
                route
                    .post("/hooks/product-a", laravel_creem::webhook)
                    .middleware(verify_creem_webhook("product_a"));
            });
        })
        .create()
}

fn json_body(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}

async fn post_signed(app: &Application, path: &str, secret: &str, body: &[u8]) -> TestResponse {
    let signature = sign_creem_webhook(secret, body);
    app.post(path)
        .header("content-type", "application/json")
        .header("creem-signature", signature)
        .body(body.to_vec())
        .await
}

async fn post_json(app: &Application, path: &str, body: &[u8]) -> TestResponse {
    app.post(path)
        .header("content-type", "application/json")
        .body(body.to_vec())
        .await
}

fn assert_processed(response: &TestResponse) {
    response.assert_status(200);
    assert_eq!(
        response.header("content-type"),
        Some("application/json"),
        "the 200 response is JSON: {}",
        response.text()
    );
    assert_eq!(response.text(), PROCESSED_BODY);
}

fn assert_missing_event_type(response: &TestResponse) {
    response.assert_status(400);
    assert_eq!(
        response.header("content-type"),
        Some("application/json"),
        "the 400 response is JSON: {}",
        response.text()
    );
    assert_eq!(response.text(), MISSING_EVENT_TYPE_BODY);
}

fn checkout_completed_payload(id: &str) -> Value {
    json!({
        "id": id,
        "eventType": "checkout.completed",
        "created_at": 1_700_000_000_000i64,
        "object": {
            "id": "chk_1",
            "customer": {"id": "cust_1", "email": "user@example.com"},
            "metadata": {"referenceId": "user_42", "plan": "pro"}
        }
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Access {
    None,
    Grant,
    Revoke,
}

#[derive(Clone, Copy)]
struct EventRow {
    event_type: &'static str,
    typed: &'static str,
    access: Access,
}

const EVENT_TABLE: [EventRow; 16] = [
    EventRow {
        event_type: "checkout.completed",
        typed: "CheckoutCompleted",
        access: Access::Grant,
    },
    EventRow {
        event_type: "dispute.created",
        typed: "DisputeCreated",
        access: Access::None,
    },
    EventRow {
        event_type: "refund.created",
        typed: "RefundCreated",
        access: Access::None,
    },
    EventRow {
        event_type: "subscription.created",
        typed: "SubscriptionCreated",
        access: Access::None,
    },
    EventRow {
        event_type: "subscription.active",
        typed: "SubscriptionActive",
        access: Access::None,
    },
    EventRow {
        event_type: "subscription.paid",
        typed: "SubscriptionPaid",
        access: Access::Grant,
    },
    EventRow {
        event_type: "subscription.canceled",
        typed: "SubscriptionCanceled",
        access: Access::Revoke,
    },
    EventRow {
        event_type: "subscription.expired",
        typed: "SubscriptionExpired",
        access: Access::Revoke,
    },
    EventRow {
        event_type: "subscription.past_due",
        typed: "SubscriptionPastDue",
        access: Access::None,
    },
    EventRow {
        event_type: "subscription.unpaid",
        typed: "SubscriptionUnpaid",
        access: Access::None,
    },
    EventRow {
        event_type: "subscription.paused",
        typed: "SubscriptionPaused",
        access: Access::None,
    },
    EventRow {
        event_type: "subscription.trialing",
        typed: "SubscriptionTrialing",
        access: Access::None,
    },
    EventRow {
        event_type: "subscription.scheduled_cancel",
        typed: "SubscriptionScheduledCancel",
        access: Access::None,
    },
    EventRow {
        event_type: "subscription.update",
        typed: "SubscriptionUpdate",
        access: Access::None,
    },
    EventRow {
        event_type: "subscription.updated",
        typed: "SubscriptionUpdate",
        access: Access::None,
    },
    EventRow {
        event_type: "payment.failed",
        typed: "PaymentFailed",
        access: Access::None,
    },
];

fn typed_event_counts(events: &EventFake) -> Vec<(&'static str, usize)> {
    macro_rules! counts {
        ($events:expr; $($name:literal => $event:ty),+ $(,)?) => {
            vec![$(($name, $events.dispatched::<$event>().len())),+]
        };
    }

    counts!(
        events;
        "CheckoutCompleted" => CheckoutCompleted,
        "DisputeCreated" => DisputeCreated,
        "RefundCreated" => RefundCreated,
        "SubscriptionCreated" => SubscriptionCreated,
        "SubscriptionActive" => SubscriptionActive,
        "SubscriptionPaid" => SubscriptionPaid,
        "SubscriptionCanceled" => SubscriptionCanceled,
        "SubscriptionExpired" => SubscriptionExpired,
        "SubscriptionPastDue" => SubscriptionPastDue,
        "SubscriptionUnpaid" => SubscriptionUnpaid,
        "SubscriptionPaused" => SubscriptionPaused,
        "SubscriptionTrialing" => SubscriptionTrialing,
        "SubscriptionScheduledCancel" => SubscriptionScheduledCancel,
        "SubscriptionUpdate" => SubscriptionUpdate,
        "PaymentFailed" => PaymentFailed,
    )
}

async fn fail_checkout_completed_with_500(_event: Event<CheckoutCompleted>) -> laravel::Result<()> {
    Err(laravel::abort(500))
}

async fn fail_grant_access_with_500(_event: Event<GrantAccess>) -> laravel::Result<()> {
    Err(laravel::abort(500))
}

async fn fail_grant_access_with_418(_event: Event<GrantAccess>) -> laravel::Result<()> {
    Err(laravel::abort(418))
}

fn assert_queueable<T: laravel::queue::Queueable>() {}

fn assert_no_handler_logs(logs: &LogLines) {
    let lines = logs.json();
    for line in &lines {
        let level = line["level"].as_str().unwrap_or_default();
        let target = line["target"].as_str().unwrap_or_default();
        assert!(
            !matches!(level, "INFO" | "WARN" | "ERROR"),
            "unexpected handler or package log line: {line:#}"
        );
        assert!(
            !target.starts_with("laravel_creem::"),
            "unexpected package log line: {line:#}"
        );
        assert_ne!(
            line["fields"]["message"], "Unhandled Creem webhook event",
            "unexpected unknown-event log line: {line:#}"
        );
    }
}

fn assert_one_reported_error(logs: &LogLines) {
    let errors = logs.reported_errors();
    assert_eq!(errors.len(), 1, "expected one reported error: {:#?}", logs.json());
    assert_eq!(errors[0]["target"], "laravel::errors");
    assert_eq!(errors[0]["level"], "ERROR");
}

fn assert_missing_secret_error(logs: &LogLines) {
    let errors = logs.reported_errors();
    assert_eq!(errors.len(), 1, "expected one reported error: {:#?}", logs.json());
    assert_eq!(errors[0]["target"], "laravel::errors");
    assert_eq!(errors[0]["level"], "ERROR");
    assert_eq!(
        errors[0]["fields"]["message"].as_str(),
        Some("Creem webhook secret is required but not configured for profile 'default'.")
    );
}

#[derive(Clone, Default)]
struct LogLines(Arc<Mutex<Vec<u8>>>);

impl LogLines {
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        static REGISTERED: LazyLock<tracing::Dispatch> = LazyLock::new(|| {
            let dispatch = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
            drop(tracing::dispatcher::set_default(&dispatch));
            dispatch
        });
        LazyLock::force(&REGISTERED);

        let lines = Self::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .json()
            .with_current_span(true)
            .with_writer(lines.clone())
            .finish();

        (lines, tracing::subscriber::set_default(subscriber))
    }

    fn raw(&self) -> String {
        let bytes = self.0.lock().unwrap();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn json(&self) -> Vec<Value> {
        self.raw()
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn error_lines(&self) -> Vec<Value> {
        self.json()
            .into_iter()
            .filter(|line| line["level"] == "ERROR")
            .collect()
    }

    fn reported_errors(&self) -> Vec<Value> {
        self.error_lines()
            .into_iter()
            .filter(|line| line["target"] == "laravel::errors")
            .collect()
    }

    fn unknown_event_lines(&self) -> Vec<Value> {
        self.json()
            .into_iter()
            .filter(|line| line["level"] == "INFO" && line["fields"]["message"] == "Unhandled Creem webhook event")
            .collect()
    }
}

impl Write for LogLines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogLines {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[laravel::test(app = default_app)]
async fn a_signed_webhook_on_the_default_path_returns_the_processed_message_without_a_session(app: Application) {
    let events = event::fake();
    let body = json_body(&checkout_completed_payload("evt_1"));

    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;

    assert_processed(&response);
    events.assert_dispatched_times::<CheckoutCompleted>(1);
    events.assert_dispatched_times::<GrantAccess>(1);
}

#[laravel::test]
async fn the_webhook_route_uses_the_configured_path() {
    let body = json_body(&checkout_completed_payload("evt_1"));

    let app = app_with_envs(&[("CREEM_WEBHOOK_SECRET", SECRET), ("CREEM_WEBHOOK_PATH", "/hooks/creem")]);
    let app_for_scope = app.clone();
    let body_for_scope = body.clone();
    app.scope(async move || {
        let events = event::fake();

        let response = post_signed(&app_for_scope, "/hooks/creem", SECRET, &body_for_scope).await;
        assert_processed(&response);
        events.assert_dispatched_times::<CheckoutCompleted>(1);
        events.assert_dispatched_times::<GrantAccess>(1);

        let response = post_signed(&app_for_scope, "/creem/webhook", SECRET, &body_for_scope).await;
        response.assert_not_found();
        events.assert_dispatched_times::<CheckoutCompleted>(1);
        events.assert_dispatched_times::<GrantAccess>(1);
    })
    .await;

    let app = app_with_envs(&[("CREEM_WEBHOOK_SECRET", SECRET), ("CREEM_WEBHOOK_PATH", "hooks/creem/")]);
    let app_for_scope = app.clone();
    app.scope(async move || {
        let events = event::fake();

        let response = post_signed(&app_for_scope, "/hooks/creem", SECRET, &body).await;
        assert_processed(&response);
        events.assert_dispatched_times::<CheckoutCompleted>(1);
    })
    .await;
}

#[laravel::test(app = configured_path_app)]
async fn the_webhook_route_reads_the_webhook_path_from_the_config_section(app: Application) {
    let body = json_body(&checkout_completed_payload("evt_1"));

    let response = post_signed(&app, "/hooks/creem", SECRET, &body).await;

    assert_processed(&response);
}

#[laravel::test(app = multi_profile_app)]
async fn an_application_route_can_use_the_public_handler_with_another_profile(app: Application) {
    let events = event::fake();
    let body = json_body(&checkout_completed_payload("evt_1"));

    let response = post_signed(&app, "/hooks/product-a", "secret_product_a", &body).await;
    assert_processed(&response);
    events.assert_dispatched_times::<CheckoutCompleted>(1);
    events.assert_dispatched_times::<GrantAccess>(1);

    let response = post_signed(&app, "/hooks/product-a", SECRET, &body).await;
    response.assert_status(403);
    events.assert_dispatched_times::<CheckoutCompleted>(1);
    events.assert_dispatched_times::<GrantAccess>(1);

    let response = post_signed(&app, "/creem/webhook", "secret_product_a", &body).await;
    response.assert_status(403);
    events.assert_dispatched_times::<CheckoutCompleted>(1);
    events.assert_dispatched_times::<GrantAccess>(1);
}

#[laravel::test]
async fn an_empty_webhook_path_registers_no_route() {
    let body = json_body(&checkout_completed_payload("evt_1"));

    for webhook_path in ["", "   "] {
        let app = common::configure()
            .with_envs([("CREEM_WEBHOOK_SECRET", SECRET)])
            .with_config(move |config, _| {
                config.section_mut::<CreemConfig>().webhook_path = webhook_path.to_owned();
            })
            .create();
        let app_for_scope = app.clone();
        let body_for_scope = body.clone();

        app.scope(async move || {
            let events = event::fake();

            let response = post_signed(&app_for_scope, "/creem/webhook", SECRET, &body_for_scope).await;
            response.assert_not_found();
            let response = post_signed(&app_for_scope, "/", SECRET, &body_for_scope).await;
            response.assert_not_found();
            events.assert_nothing_dispatched();
        })
        .await;
    }

    let app = app_with_envs(&[("CREEM_WEBHOOK_SECRET", SECRET), ("CREEM_WEBHOOK_PATH", "")]);
    let app_for_scope = app.clone();
    app.scope(async move || {
        let events = event::fake();

        let response = post_signed(&app_for_scope, "/creem/webhook", SECRET, &body).await;
        assert_processed(&response);
        events.assert_dispatched_times::<CheckoutCompleted>(1);
    })
    .await;
}

#[laravel::test(app = default_app)]
async fn the_default_route_rejects_a_missing_or_wrong_signature_before_the_handler(app: Application) {
    let events = event::fake();
    let body = json_body(&checkout_completed_payload("evt_1"));

    let (logs, _guard) = LogLines::capture();

    let response = post_json(&app, "/creem/webhook", &body).await;
    response.assert_status(401);

    let wrong_signature = sign_creem_webhook("wrong_secret", &body);
    assert_eq!(wrong_signature.len(), 64);
    let response = app
        .post("/creem/webhook")
        .header("content-type", "application/json")
        .header("creem-signature", wrong_signature)
        .body(body)
        .await;
    response.assert_status(403);

    events.assert_nothing_dispatched();
    assert_no_handler_logs(&logs);
}

#[laravel::test(app = common::create)]
async fn the_default_route_returns_500_without_a_default_secret(app: Application) {
    let events = event::fake();
    let body = json_body(&checkout_completed_payload("evt_1"));
    let (logs, _guard) = LogLines::capture();

    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;

    response.assert_status(500);
    events.assert_nothing_dispatched();
    assert_missing_secret_error(&logs);
}

#[laravel::test]
async fn each_event_type_dispatches_its_event_once() {
    for (index, row) in EVENT_TABLE.iter().enumerate() {
        let event_type = row.event_type;
        let typed = row.typed;
        let access = row.access;

        let app = default_app();
        let app_for_scope = app.clone();
        let payload = json!({
            "id": format!("evt_{index}"),
            "eventType": event_type,
            "created_at": 1_700_000_000_000i64,
            "object": {"id": "obj_1"},
        });
        let body = json_body(&payload);

        app.scope(async move || {
            let events = event::fake();

            let response = post_signed(&app_for_scope, "/creem/webhook", SECRET, &body).await;
            assert_processed(&response);

            let counts = typed_event_counts(&events);
            for (name, count) in &counts {
                if *name == typed {
                    assert_eq!(*count, 1, "{event_type}: expected {typed} once, got {counts:?}");
                } else {
                    assert_eq!(*count, 0, "{event_type}: unexpected {name}, got {counts:?}");
                }
            }

            match access {
                Access::Grant => {
                    events.assert_dispatched_times::<GrantAccess>(1);
                    events.assert_dispatched_times::<RevokeAccess>(0);
                }
                Access::Revoke => {
                    events.assert_dispatched_times::<GrantAccess>(0);
                    events.assert_dispatched_times::<RevokeAccess>(1);
                }
                Access::None => {
                    events.assert_dispatched_times::<GrantAccess>(0);
                    events.assert_dispatched_times::<RevokeAccess>(0);
                }
            }
        })
        .await;
    }
}

#[laravel::test(app = default_app)]
async fn a_typed_event_carries_the_envelope_object_and_payload(app: Application) {
    let events = event::fake();
    let object = json!({
        "id": "chk_1",
        "customer": {"id": "cust_1", "email": "user@example.com"},
        "metadata": {"plan": "pro"}
    });
    let payload = json!({
        "id": "evt_1",
        "eventType": "checkout.completed",
        "created_at": 1_700_000_000_000i64,
        "object": object.clone(),
    });
    let body = json_body(&payload);

    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);

    let dispatched = events.dispatched::<CheckoutCompleted>();
    assert_eq!(dispatched.len(), 1, "expected one CheckoutCompleted event");
    let event = &dispatched[0];
    assert_eq!(event.event_id, "evt_1");
    assert_eq!(event.event_type, "checkout.completed");
    assert_eq!(event.created_at, 1_700_000_000_000);
    assert_eq!(event.object, object);
    assert_eq!(event.payload, payload);
}

#[laravel::test(app = default_app)]
async fn subscription_update_and_updated_both_dispatch_subscription_update(app: Application) {
    let events = event::fake();

    for (index, event_type) in ["subscription.update", "subscription.updated"].into_iter().enumerate() {
        let payload = json!({
            "id": format!("evt_{index}"),
            "eventType": event_type,
            "created_at": 1_700_000_000_000i64,
            "object": {"id": "sub_1"},
        });
        let body = json_body(&payload);

        let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
        assert_processed(&response);

        let dispatched = events.dispatched::<SubscriptionUpdate>();
        assert_eq!(
            dispatched.len(),
            index + 1,
            "SubscriptionUpdate count after {event_type}"
        );
        assert_eq!(dispatched[index].event_type, event_type);
        events.assert_not_dispatched::<GrantAccess>();
        events.assert_not_dispatched::<RevokeAccess>();
    }
}

#[laravel::test(app = default_app)]
async fn a_missing_envelope_field_uses_the_fallback(app: Application) {
    let events = event::fake();

    let payload = json!({
        "eventType": "subscription.created",
        "created_at": 1_700_000_000_000i64,
        "object": {},
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let dispatched = events.dispatched::<SubscriptionCreated>();
    assert_eq!(dispatched.len(), 1);
    assert_eq!(dispatched[0].event_id, "evt_unknown");

    let payload = json!({
        "id": 123,
        "eventType": "subscription.created",
        "created_at": 1_700_000_000_000i64,
        "object": {"id": "chk_from_object"},
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let dispatched = events.dispatched::<SubscriptionCreated>();
    assert_eq!(dispatched.len(), 2);
    assert_eq!(dispatched[1].event_id, "chk_from_object");

    let payload = json!({
        "id": "evt_without_created_at",
        "eventType": "subscription.created",
        "object": {},
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let dispatched = events.dispatched::<SubscriptionCreated>();
    assert_eq!(dispatched.len(), 3);
    assert!(
        dispatched[2].created_at > 0,
        "expected a positive created_at, got {}",
        dispatched[2].created_at
    );

    let payload = json!({
        "id": "evt_without_object",
        "eventType": "subscription.created",
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let dispatched = events.dispatched::<SubscriptionCreated>();
    assert_eq!(dispatched.len(), 4);
    assert_eq!(dispatched[3].object, json!({}));
}

#[laravel::test]
async fn a_repeated_delivery_dispatches_the_events_again() {
    let same_payload = checkout_completed_payload("evt_same");
    let same_body = json_body(&same_payload);

    let app = default_app();
    let app_for_scope = app.clone();
    app.scope(async move || {
        let events = event::fake();

        for _ in 0..2 {
            let response = post_signed(&app_for_scope, "/creem/webhook", SECRET, &same_body).await;
            assert_processed(&response);
        }

        events.assert_dispatched_times::<CheckoutCompleted>(2);
        events.assert_dispatched_times::<GrantAccess>(2);

        let checkouts = events.dispatched::<CheckoutCompleted>();
        assert_eq!(checkouts.len(), 2);
        assert_eq!(checkouts[0].event_id, "evt_same");
        assert_eq!(checkouts[1].event_id, "evt_same");

        let grants = events.dispatched::<GrantAccess>();
        assert_eq!(grants.len(), 2);
        assert_eq!(grants[0].event_id, "evt_same");
        assert_eq!(grants[1].event_id, "evt_same");
        assert_eq!(grants[0].event_type, "checkout.completed");
        assert_eq!(grants[1].event_type, "checkout.completed");
    })
    .await;

    let app = default_app();
    let app_for_scope = app.clone();
    let checkout_body = json_body(&checkout_completed_payload("evt_checkout"));
    let paid_body = json_body(&json!({
        "id": "evt_paid",
        "eventType": "subscription.paid",
        "created_at": 1_700_000_001_000i64,
        "object": {
            "id": "sub_1",
            "customer": {"id": "cust_1", "email": "user@example.com"},
            "metadata": {"referenceId": "user_42", "plan": "pro"}
        }
    }));

    app.scope(async move || {
        let events = event::fake();

        let response = post_signed(&app_for_scope, "/creem/webhook", SECRET, &checkout_body).await;
        assert_processed(&response);
        let response = post_signed(&app_for_scope, "/creem/webhook", SECRET, &paid_body).await;
        assert_processed(&response);

        events.assert_dispatched_times::<CheckoutCompleted>(1);
        events.assert_dispatched_times::<SubscriptionPaid>(1);
        events.assert_dispatched_times::<GrantAccess>(2);
        events.assert_not_dispatched::<RevokeAccess>();

        let grants = events.dispatched::<GrantAccess>();
        assert_eq!(grants.len(), 2);
        let first = &grants[0];
        let second = &grants[1];
        assert_eq!(first.event_id, "evt_checkout");
        assert_eq!(first.event_type, "checkout.completed");
        assert_eq!(second.event_id, "evt_paid");
        assert_eq!(second.event_type, "subscription.paid");
    })
    .await;
}

#[laravel::test(app = default_app)]
async fn a_body_without_a_valid_event_type_returns_400(app: Application) {
    let events = event::fake();
    let cases = [
        json!({"id": "evt_1"}),
        json!({"eventType": ""}),
        json!({"eventType": "   "}),
        json!({"eventType": 123}),
        json!([]),
        json!("text"),
    ];

    let (logs, _guard) = LogLines::capture();
    for case in &cases {
        let body = json_body(case);
        let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
        assert_missing_event_type(&response);
    }

    events.assert_nothing_dispatched();
    assert_no_handler_logs(&logs);
}

#[laravel::test(app = default_app)]
async fn a_body_that_is_not_json_returns_400(app: Application) {
    let events = event::fake();
    let body: &[u8] = b"not json";

    let (logs, _guard) = LogLines::capture();

    let response = post_signed(&app, "/creem/webhook", SECRET, body).await;
    response.assert_status(400);

    let response = post_json(&app, "/creem/webhook", body).await;
    response.assert_status(401);

    events.assert_nothing_dispatched();
    assert_no_handler_logs(&logs);
}

#[laravel::test]
async fn a_failing_typed_listener_returns_500() {
    let grant_count = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&grant_count);
    let app = common::configure()
        .with_envs([("CREEM_WEBHOOK_SECRET", SECRET)])
        .with_events(move |events, _| {
            events.listen(fail_checkout_completed_with_500);
            let counter = Arc::clone(&counter);
            events.listen(move |_event: Event<GrantAccess>| {
                let counter = Arc::clone(&counter);
                async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                }
            });
        })
        .create();
    let body = json_body(&checkout_completed_payload("evt_1"));
    let (logs, _guard) = LogLines::capture();

    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;

    response.assert_status(500);
    assert_one_reported_error(&logs);
    assert_eq!(grant_count.load(Ordering::SeqCst), 0);
}

#[laravel::test]
async fn a_failing_access_listener_returns_500() {
    let checkout_count = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&checkout_count);
    let app = common::configure()
        .with_envs([("CREEM_WEBHOOK_SECRET", SECRET)])
        .with_events(move |events, _| {
            let counter = Arc::clone(&counter);
            events.listen(move |_event: Event<CheckoutCompleted>| {
                let counter = Arc::clone(&counter);
                async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                }
            });
            events.listen(fail_grant_access_with_500);
        })
        .create();
    let body = json_body(&checkout_completed_payload("evt_1"));
    let (logs, _guard) = LogLines::capture();

    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;

    response.assert_status(500);
    assert_one_reported_error(&logs);
    assert_eq!(checkout_count.load(Ordering::SeqCst), 1);

    let app = common::configure()
        .with_envs([("CREEM_WEBHOOK_SECRET", SECRET)])
        .with_events(|events, _| {
            events.listen(fail_grant_access_with_418);
        })
        .create();
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    response.assert_status(418);
}

#[laravel::test(app = default_app)]
async fn grant_access_is_dispatched_for_checkout_completed_and_subscription_paid(app: Application) {
    let events = event::fake();
    let customer = json!({"id": "cust_1", "email": "user@example.com"});
    let metadata = json!({"referenceId": "user_42", "plan": "pro"});

    let cases = [
        ("checkout.completed", "evt_checkout", 1_700_000_000_000i64),
        ("subscription.paid", "evt_paid", 1_700_000_001_000i64),
    ];

    for (index, (event_type, id, created_at)) in cases.into_iter().enumerate() {
        let payload = json!({
            "id": id,
            "eventType": event_type,
            "created_at": created_at,
            "object": {
                "id": "obj_1",
                "customer": customer.clone(),
                "metadata": metadata.clone(),
            },
        });
        let body = json_body(&payload);
        let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
        assert_processed(&response);

        let grants = events.dispatched::<GrantAccess>();
        assert_eq!(grants.len(), index + 1, "GrantAccess count after {event_type}");
        let grant = &grants[index];
        assert_eq!(grant.event_id, id);
        assert_eq!(grant.event_type, event_type);
        assert_eq!(grant.created_at, created_at);
        assert_eq!(grant.customer, Some(customer.clone()));
        assert_eq!(grant.metadata["referenceId"], json!("user_42"));
        assert_eq!(grant.metadata["plan"], json!("pro"));
        assert_eq!(grant.payload, payload);
        events.assert_not_dispatched::<RevokeAccess>();
    }

    events.assert_dispatched_times::<CheckoutCompleted>(1);
    events.assert_dispatched_times::<SubscriptionPaid>(1);
    events.assert_dispatched_times::<GrantAccess>(2);
}

#[laravel::test(app = default_app)]
async fn revoke_access_is_dispatched_for_canceled_and_expired(app: Application) {
    let events = event::fake();
    let customer = json!({"id": "cust_1", "email": "user@example.com"});
    let metadata = json!({"referenceId": "user_42"});

    let cases = [
        ("subscription.canceled", "evt_canceled", 1_700_000_000_000i64),
        ("subscription.expired", "evt_expired", 1_700_000_001_000i64),
    ];

    for (index, (event_type, id, created_at)) in cases.into_iter().enumerate() {
        let payload = json!({
            "id": id,
            "eventType": event_type,
            "created_at": created_at,
            "object": {
                "id": "obj_1",
                "customer": customer.clone(),
                "metadata": metadata.clone(),
            },
        });
        let body = json_body(&payload);
        let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
        assert_processed(&response);

        let revokes = events.dispatched::<RevokeAccess>();
        assert_eq!(revokes.len(), index + 1, "RevokeAccess count after {event_type}");
        let revoke = &revokes[index];
        assert_eq!(revoke.event_id, id);
        assert_eq!(revoke.event_type, event_type);
        assert_eq!(revoke.created_at, created_at);
        assert_eq!(revoke.customer, Some(customer.clone()));
        assert_eq!(revoke.metadata["referenceId"], json!("user_42"));
        assert_eq!(revoke.payload, payload);
        events.assert_not_dispatched::<GrantAccess>();
    }

    events.assert_dispatched_times::<SubscriptionCanceled>(1);
    events.assert_dispatched_times::<SubscriptionExpired>(1);
    events.assert_dispatched_times::<RevokeAccess>(2);
}

#[laravel::test]
async fn access_events_are_not_dispatched_for_other_event_types() {
    let rows: Vec<EventRow> = EVENT_TABLE
        .iter()
        .filter(|row| row.access == Access::None)
        .copied()
        .collect();
    assert_eq!(rows.len(), 12);

    for row in rows {
        let app = default_app();
        let app_for_scope = app.clone();
        let payload = json!({
            "id": "evt_1",
            "eventType": row.event_type,
            "created_at": 1_700_000_000_000i64,
            "object": {"id": "obj_1"},
        });
        let body = json_body(&payload);
        let event_type = row.event_type;
        let typed = row.typed;

        app.scope(async move || {
            let events = event::fake();
            let response = post_signed(&app_for_scope, "/creem/webhook", SECRET, &body).await;
            assert_processed(&response);
            events.assert_not_dispatched::<GrantAccess>();
            events.assert_not_dispatched::<RevokeAccess>();
            let counts = typed_event_counts(&events);
            let expected = counts
                .iter()
                .find(|(name, _)| *name == typed)
                .expect("a typed event name");
            assert_eq!(expected.1, 1, "{event_type}: expected {typed} once, got {counts:?}");
        })
        .await;
    }

    let app = default_app();
    let app_for_scope = app.clone();
    let payload = json!({
        "id": "evt_unknown",
        "eventType": "credit.granted",
        "created_at": 1_700_000_000_000i64,
        "object": {"id": "obj_1"},
    });
    let body = json_body(&payload);

    app.scope(async move || {
        let events = event::fake();
        let response = post_signed(&app_for_scope, "/creem/webhook", SECRET, &body).await;
        assert_processed(&response);
        events.assert_nothing_dispatched();
    })
    .await;
}

#[laravel::test(app = default_app)]
async fn a_customer_that_is_an_id_and_a_payload_without_a_customer_do_not_error(app: Application) {
    let events = event::fake();

    let payload = json!({
        "id": "evt_checkout_string_customer",
        "eventType": "checkout.completed",
        "created_at": 1_700_000_000_000i64,
        "object": {"id": "chk_1", "customer": "cust_123"},
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let grants = events.dispatched::<GrantAccess>();
    let grant = grants.last().expect("a GrantAccess event");
    assert_eq!(grant.customer, Some(json!("cust_123")));

    let payload = json!({
        "id": "evt_canceled_without_customer",
        "eventType": "subscription.canceled",
        "created_at": 1_700_000_000_000i64,
        "object": {"id": "sub_1"},
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let revokes = events.dispatched::<RevokeAccess>();
    let revoke = revokes.last().expect("a RevokeAccess event");
    assert_eq!(revoke.customer, None);
    assert!(revoke.metadata.is_empty());

    let payload = json!({
        "id": "evt_canceled_null_customer",
        "eventType": "subscription.canceled",
        "created_at": 1_700_000_000_000i64,
        "object": {"id": "sub_1", "customer": null},
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let revokes = events.dispatched::<RevokeAccess>();
    let revoke = revokes.last().expect("a RevokeAccess event");
    assert_eq!(revoke.customer, None);
    assert!(revoke.metadata.is_empty());

    let payload = json!({
        "id": "evt_canceled_without_object",
        "eventType": "subscription.canceled",
        "created_at": 1_700_000_000_000i64,
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let revokes = events.dispatched::<RevokeAccess>();
    let revoke = revokes.last().expect("a RevokeAccess event");
    assert_eq!(revoke.customer, None);
    assert!(revoke.metadata.is_empty());

    let payload = json!({
        "id": "evt_checkout_bad_metadata",
        "eventType": "checkout.completed",
        "created_at": 1_700_000_000_000i64,
        "object": {"id": "chk_1", "metadata": "not-an-object"},
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let grants = events.dispatched::<GrantAccess>();
    let grant = grants.last().expect("a GrantAccess event");
    assert_eq!(grant.customer, None);
    assert!(grant.metadata.is_empty());

    let payload = json!({
        "id": "evt_checkout_without_metadata",
        "eventType": "checkout.completed",
        "created_at": 1_700_000_000_000i64,
        "object": {"id": "chk_1"},
    });
    let body = json_body(&payload);
    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;
    assert_processed(&response);
    let grants = events.dispatched::<GrantAccess>();
    let grant = grants.last().expect("a GrantAccess event");
    assert_eq!(grant.customer, None);
    assert!(grant.metadata.is_empty());
}

#[laravel::test(app = default_app)]
async fn an_unknown_event_returns_200_and_logs_only_the_type_and_id(app: Application) {
    let events = event::fake();
    let payload = json!({
        "id": "evt_unknown_1",
        "eventType": "credit.granted",
        "object": {"detail": "payload_sentinel_xyz"},
    });
    let body = json_body(&payload);
    let (logs, _guard) = LogLines::capture();

    let response = post_signed(&app, "/creem/webhook", SECRET, &body).await;

    assert_processed(&response);
    events.assert_nothing_dispatched();

    let lines = logs.unknown_event_lines();
    assert_eq!(lines.len(), 1, "expected one unknown-event log: {:#?}", logs.json());
    assert_eq!(lines[0]["level"], "INFO");
    assert_eq!(lines[0]["fields"]["message"], "Unhandled Creem webhook event");
    assert_eq!(lines[0]["fields"]["event_type"], "credit.granted");
    assert_eq!(lines[0]["fields"]["event_id"], "evt_unknown_1");
    assert!(
        !logs.raw().contains("payload_sentinel_xyz"),
        "logs leak the payload: {}",
        logs.raw()
    );
}

#[laravel::test]
fn every_event_type_is_queueable() {
    assert_queueable::<CheckoutCompleted>();
    assert_queueable::<DisputeCreated>();
    assert_queueable::<RefundCreated>();
    assert_queueable::<SubscriptionCreated>();
    assert_queueable::<SubscriptionActive>();
    assert_queueable::<SubscriptionPaid>();
    assert_queueable::<SubscriptionCanceled>();
    assert_queueable::<SubscriptionExpired>();
    assert_queueable::<SubscriptionPastDue>();
    assert_queueable::<SubscriptionUnpaid>();
    assert_queueable::<SubscriptionPaused>();
    assert_queueable::<SubscriptionTrialing>();
    assert_queueable::<SubscriptionScheduledCancel>();
    assert_queueable::<SubscriptionUpdate>();
    assert_queueable::<PaymentFailed>();
    assert_queueable::<GrantAccess>();
    assert_queueable::<RevokeAccess>();
}
