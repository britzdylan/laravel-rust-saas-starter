use std::fs;
use std::path::PathBuf;

use app::http::codes;
use app::http::envelope::Failure;
use app::services::billing::{BillingProvider, CheckoutRequest};
use laravel::http::client;
use laravel::prelude::Json;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const KEY: &str = "creem_test_key";

fn directory() -> PathBuf {
    std::env::temp_dir().join(format!("app-billing-logs-{}", std::process::id()))
}

fn routing(routing: &mut laravel::routing::Routing, _: &laravel::config::Config) {
    routing.api(|route| {
        route.get("/test/billing/portal", billing_portal);
    });
}

async fn billing_portal(billing: Inject<dyn BillingProvider>) -> laravel::Result<Json<Value>> {
    let url = billing.customer_portal("cust_123").await?;

    Ok(Json(json!({ "url": url })))
}

/// The logger belongs to the whole process, so this file has one test.
fn logging_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("CREEM_API_KEY", KEY),
            ("CREEM_TEST_MODE", "true"),
            ("LOG_CHANNEL", "daily"),
            ("LOG_FORMAT", "json"),
            ("LOG_LEVEL", "debug"),
            ("OTEL_SDK_DISABLED", "true"),
        ])
        .with_config(|config, _| config.logging.path = directory())
        .with_routing(routing)
        .create()
}

fn checkout_request() -> CheckoutRequest {
    CheckoutRequest {
        product_id: "prod_pro_monthly".to_owned(),
        success_url: "https://app.test/teams/7/billing/return".to_owned(),
        customer_email: "owner@example.com".to_owned(),
        team_id: 7,
    }
}

fn assert_billing_error<T: std::fmt::Debug>(result: laravel::Result<T>) {
    let error = result.expect_err("expected a billing error");
    assert_eq!(error.status().as_u16(), 502);
    let failure = error
        .downcast_ref::<Failure>()
        .expect("the error is an envelope Failure");
    assert_eq!(failure.0, codes::E_BILLING);
    let text = error.to_string();
    for forbidden in [KEY, "creem-secret-body", "owner@example.com", "new@example.com"] {
        assert!(
            !text.contains(forbidden),
            "the error text contains `{forbidden}`: {text}"
        );
    }
}

fn read_lines() -> Vec<(String, Value)> {
    let mut lines = Vec::new();
    for entry in fs::read_dir(directory()).expect("the log directory exists") {
        let path = entry.expect("a log file").path();
        let contents = fs::read_to_string(&path).expect("read a log file");
        for line in contents.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let value = serde_json::from_str::<Value>(line)
                .unwrap_or_else(|error| panic!("invalid JSON log line `{line}`: {error}"));
            lines.push((line.to_owned(), value));
        }
    }
    lines
}

fn warning_lines(lines: &[(String, Value)]) -> Vec<&Value> {
    lines
        .iter()
        .filter(|(_, line)| line["level"] == "warning" && line["message"] == "Creem request failed")
        .map(|(_, line)| line)
        .collect()
}

#[laravel::test(app = logging_app)]
async fn creem_failures_log_a_safe_warning_and_never_the_key(app: Application) -> laravel::Result<()> {
    let _ = fs::remove_dir_all(directory());
    fs::create_dir_all(directory())?;
    let logger = app.init_logging()?;
    let billing = app.resolve::<dyn BillingProvider>().await;

    // A successful call.
    {
        let http = client::fake().with(
            "*/v1/customers/billing",
            client::response()
                .status(200)
                .json(json!({ "customer_portal_link": "https://creem.io/portal/xyz" })),
        );
        assert_eq!(
            billing.customer_portal("cust_123").await?,
            "https://creem.io/portal/xyz"
        );
        http.assert_sent_count(1);
    }

    // A failing call for each operation.
    {
        let http = client::fake().with(
            "*",
            client::response()
                .status(500)
                .body("Creem error creem-secret-body owner@example.com"),
        );
        assert_billing_error(billing.create_checkout(checkout_request()).await);
        assert_billing_error(billing.customer_portal("cust_123").await);
        assert_billing_error(billing.cancel_subscription("sub_123").await);
        assert_billing_error(billing.recent_invoices("cust_123", 3).await);
        assert_billing_error(billing.update_customer_email("cust_123", "new@example.com").await);
        http.assert_sent_count(5);
    }

    // A 401 whose body repeats the key, through the provider and through the API route.
    {
        let http = client::fake().with(
            "*/v1/customers/billing",
            client::response()
                .status(401)
                .body(format!("bad key {KEY} creem-secret-body owner@example.com")),
        );
        assert_billing_error(billing.customer_portal("cust_123").await);
        app.get("/api/test/billing/portal")
            .await
            .assert_status(502)
            .assert_json(json!({ "success": false, "message": "E_BILLING", "status": 502 }))
            .assert_dont_see(KEY)
            .assert_dont_see("creem-secret-body")
            .assert_dont_see("owner@example.com");
        http.assert_sent_count(2);
    }

    // A transport failure has no HTTP status.
    {
        let http = client::fake().with("*/v1/customers/billing", client::failed_connection());
        assert_billing_error(billing.customer_portal("cust_123").await);
        http.assert_sent_count(1);
    }

    drop(logger);
    let lines = read_lines();
    let _ = fs::remove_dir_all(directory());

    for (raw, _) in &lines {
        for forbidden in [KEY, "creem-secret-body", "owner@example.com", "new@example.com"] {
            assert!(!raw.contains(forbidden), "a log line contains `{forbidden}`: {raw}");
        }
    }

    let warnings = warning_lines(&lines);
    for operation in [
        "create_checkout",
        "customer_portal",
        "cancel_subscription",
        "recent_invoices",
        "update_customer_email",
    ] {
        let found = warnings
            .iter()
            .any(|line| line["fields"]["operation"] == operation && line["fields"]["status"] == 500);
        assert!(found, "no 500 warning for operation `{operation}`");
    }

    let transport = warnings
        .iter()
        .find(|line| line["fields"]["operation"] == "customer_portal" && line["fields"].get("status").is_none())
        .unwrap_or_else(|| panic!("no warning without a status for a transport failure: {warnings:?}"));
    assert_eq!(transport["fields"], json!({ "operation": "customer_portal" }));

    let unauthorized: Vec<_> = warnings
        .iter()
        .filter(|line| line["fields"]["operation"] == "customer_portal" && line["fields"]["status"] == 401)
        .copied()
        .collect();
    assert!(!unauthorized.is_empty(), "no 401 warning for customer_portal");
    for line in unauthorized {
        assert_eq!(line["fields"], json!({ "operation": "customer_portal", "status": 401 }));
    }

    for line in &warnings {
        let fields = line["fields"].as_object().expect("the warning has structured fields");
        for key in fields.keys() {
            assert!(
                key == "operation" || key == "status",
                "the warning has an unexpected field `{key}`"
            );
        }
    }

    Ok(())
}
