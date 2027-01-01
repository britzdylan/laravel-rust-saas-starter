use std::fs;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

use app::models::{Team, User};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const WEBHOOK_PATH: &str = "/api/billing/webhook";
const WEBHOOK_SECRET: &str = "secret_default";

fn directory() -> PathBuf {
    std::env::temp_dir().join(format!("app-billing-webhook-logs-{}", std::process::id()))
}

fn logging_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("CREEM_WEBHOOK_SECRET", WEBHOOK_SECRET),
            ("CREEM_WEBHOOK_PATH", WEBHOOK_PATH),
            ("CREEM_PRODUCT_ID_PRO_MONTHLY", "prod_pro_monthly"),
            ("CREEM_PRODUCT_ID_PRO_YEARLY", "prod_pro_yearly"),
            ("CREEM_PRODUCT_ID_BUSINESS_MONTHLY", "prod_business_monthly"),
            ("CREEM_PRODUCT_ID_BUSINESS_YEARLY", "prod_business_yearly"),
            ("LOG_CHANNEL", "daily"),
            ("LOG_FORMAT", "json"),
            ("LOG_LEVEL", "info"),
            ("OTEL_SDK_DISABLED", "true"),
        ])
        .with_config(|config, _| config.logging.path = directory())
        .create()
}

fn read_log_lines() -> Vec<Value> {
    let Ok(entries) = fs::read_dir(directory()) else {
        return Vec::new();
    };

    let mut lines = Vec::new();
    for entry in entries.flatten() {
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        for line in contents.lines() {
            if let Ok(value) = serde_json::from_str::<Value>(line) {
                lines.push(value);
            }
        }
    }
    lines
}

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").email("ada@example.com"))
        .create()
        .await
}

fn subscription_body(event_id: &str, event_type: &str, created_at: i64, object: Value) -> Value {
    json!({
        "id": event_id,
        "eventType": event_type,
        "created_at": created_at,
        "object": object,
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

fn level_counts() -> (usize, usize) {
    let lines = read_log_lines();
    let info = lines.iter().filter(|line| line["level"] == "info").count();
    let warnings = lines.iter().filter(|line| line["level"] == "warning").count();
    (info, warnings)
}

fn wait_for_level_counts(expected_info: usize, expected_warnings: usize) {
    for _ in 0..100 {
        if level_counts() == (expected_info, expected_warnings) {
            return;
        }
        sleep(Duration::from_millis(20));
    }
    panic!(
        "expected {expected_info} info and {expected_warnings} warning lines, got {:?}",
        read_log_lines()
    );
}

/// The logger belongs to the whole process, so this file has one test.
#[laravel::test(app = logging_app)]
async fn refund_and_ignored_events_log_fields_without_the_payload(app: Application) -> laravel::Result<()> {
    let _ = fs::remove_dir_all(directory());
    fs::create_dir_all(directory())?;
    let logger = app.init_logging()?;
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let team_id = acme.id.to_string();
    let mut sent = Vec::new();

    let refund = json!({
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
    assert_processed(&post_signed(&app, &refund).await);
    sent.push(refund);

    let ignored = [
        (
            "evt_log_team_missing",
            "subscription.active",
            json!({
                "id": "sub_log_team_missing",
                "product": "prod_pro_monthly",
                "status": "active",
            }),
        ),
        (
            "evt_log_team_unknown",
            "subscription.active",
            json!({
                "id": "sub_log_team_unknown",
                "product": "prod_pro_monthly",
                "status": "active",
                "metadata": { "team_id": "999999999999" },
            }),
        ),
        (
            "evt_log_sub_missing",
            "subscription.active",
            json!({
                "product": "prod_pro_monthly",
                "status": "active",
                "metadata": { "team_id": team_id },
            }),
        ),
        (
            "evt_log_product_missing",
            "subscription.active",
            json!({
                "id": "sub_log_product_missing",
                "status": "active",
                "metadata": { "team_id": team_id },
            }),
        ),
        (
            "evt_log_status_unknown",
            "subscription.update",
            json!({
                "id": "sub_log_status_unknown",
                "product": "prod_pro_monthly",
                "status": "incomplete",
                "metadata": { "team_id": team_id },
            }),
        ),
    ];

    for (index, (event_id, event_type, object)) in ignored.into_iter().enumerate() {
        let body = subscription_body(event_id, event_type, 1_700_000_000_000 + index as i64 * 1000, object);
        assert_processed(&post_signed(&app, &body).await);
        sent.push(body);
    }

    let applied = subscription_body(
        "evt_applied",
        "subscription.active",
        1_700_000_000_000,
        json!({
            "id": "sub_applied",
            "product": "prod_pro_monthly",
            "status": "active",
            "metadata": { "team_id": team_id },
        }),
    );
    assert_processed(&post_signed(&app, &applied).await);

    wait_for_level_counts(1, 5);
    let counts_before = level_counts();

    let unlistened = [
        (
            "evt_unlistened_created",
            "subscription.created",
            json!({
                "id": "sub_applied",
                "product": "prod_business_monthly",
                "status": "active",
                "metadata": { "team_id": team_id },
            }),
        ),
        (
            "evt_unlistened_checkout",
            "checkout.completed",
            json!({ "id": "chk_1", "status": "completed" }),
        ),
        (
            "evt_unlistened_payment",
            "payment.failed",
            json!({ "id": "pay_1", "status": "failed" }),
        ),
        (
            "evt_unlistened_dispute",
            "dispute.created",
            json!({ "id": "dis_1", "status": "open" }),
        ),
    ];

    for (index, (event_id, event_type, object)) in unlistened.into_iter().enumerate() {
        let body = subscription_body(event_id, event_type, 1_700_000_002_000 + index as i64 * 1000, object);
        assert_processed(&post_signed(&app, &body).await);
        sent.push(body);
    }

    sleep(Duration::from_millis(200));
    assert_eq!(
        level_counts(),
        counts_before,
        "the four unlistened events wrote an info or warning line"
    );

    let failed = subscription_body(
        "evt_failed",
        "subscription.active",
        1_700_000_001_000,
        json!({
            "id": "sub_failed",
            "product": "p".repeat(300),
            "status": "active",
            "metadata": { "team_id": team_id },
        }),
    );
    let _ = post_signed(&app, &failed).await;

    drop(logger);
    let lines = read_log_lines();
    let _ = fs::remove_dir_all(directory());

    let info: Vec<&Value> = lines.iter().filter(|line| line["level"] == "info").collect();
    assert_eq!(info.len(), 1, "expected one info line in {lines:?}");
    let refund_line = info[0];
    assert_eq!(refund_line["message"], "Creem refund created");
    assert_eq!(refund_line["target"], "app::listeners::billing");
    assert_eq!(refund_line["fields"]["event_id"], "evt_refund_1");
    assert_eq!(refund_line["fields"]["event_type"], "refund.created");

    let warnings: Vec<&Value> = lines.iter().filter(|line| line["level"] == "warning").collect();
    assert_eq!(warnings.len(), 5, "expected five warning lines in {lines:?}");

    let expected_warnings = [
        ("evt_log_team_missing", "subscription.active", "missing team id"),
        ("evt_log_team_unknown", "subscription.active", "unknown team"),
        ("evt_log_sub_missing", "subscription.active", "missing subscription id"),
        ("evt_log_product_missing", "subscription.active", "missing product id"),
        (
            "evt_log_status_unknown",
            "subscription.update",
            "unknown subscription status",
        ),
    ];

    for (event_id, event_type, reason) in expected_warnings {
        let warning = warnings
            .iter()
            .find(|line| line["fields"]["event_id"] == event_id)
            .unwrap_or_else(|| panic!("no warning line for {event_id} in {warnings:?}"));
        assert_eq!(warning["message"], "Creem webhook event ignored");
        assert_eq!(warning["target"], "app::actions::billing", "event {event_id}");
        assert_eq!(warning["fields"]["event_type"], event_type, "event {event_id}");
        assert_eq!(warning["fields"]["reason"], reason, "event {event_id}");
    }

    let errors: Vec<&Value> = lines.iter().filter(|line| line["level"] == "error").collect();
    assert_eq!(errors.len(), 1, "expected one error line in {lines:?}");
    assert_eq!(errors[0]["target"], "laravel::errors");

    for line in &lines {
        let serialized = serde_json::to_string(line)?;
        for needle in ["payload_sentinel_xyz", "secret@example.com", "\"metadata\""] {
            assert!(
                !serialized.contains(needle),
                "log line contains `{needle}`: {serialized}"
            );
        }
        for body in &sent {
            let payload = serde_json::to_string(body)?;
            assert!(
                !serialized.contains(&payload),
                "log line contains the full payload: {serialized}"
            );
        }
    }

    Ok(())
}
