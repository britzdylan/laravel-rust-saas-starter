use std::fs;
use std::path::PathBuf;

use app::services::billing::{BillingOperation, BillingProvider, CheckoutRequest};
use laravel::container::Inject;
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const KEY: &str = "creem_test_key";

const ALL_OPERATIONS: [BillingOperation; 5] = [
    BillingOperation::CreateCheckout,
    BillingOperation::CustomerPortal,
    BillingOperation::CancelSubscription,
    BillingOperation::RecentInvoices,
    BillingOperation::UpdateCustomerEmail,
];

fn directory() -> PathBuf {
    std::env::temp_dir().join(format!("app-billing-logs-{}", std::process::id()))
}

async fn billing_portal(billing: Inject<dyn BillingProvider>) -> laravel::Result<Json<Value>> {
    let url = billing.customer_portal("cust_123").await?;

    Ok(Json(json!({ "url": url })))
}

fn logging_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("CREEM_API_KEY", KEY),
            ("CREEM_WEBHOOK_SECRET", ""),
            ("CREEM_TEST_MODE", "true"),
            ("CREEM_API_URL", ""),
            ("CREEM_TEST_API_URL", ""),
            ("CREEM_WEBHOOK_PATH", ""),
            ("LOG_CHANNEL", "daily"),
            ("LOG_FORMAT", "json"),
            ("LOG_LEVEL", "debug"),
            ("OTEL_SDK_DISABLED", "true"),
        ])
        .with_config(|config, _| config.logging.path = directory())
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/test/billing/portal", billing_portal);
            });
        })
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

fn checkout_request() -> CheckoutRequest {
    CheckoutRequest {
        product_id: "prod_pro_monthly".to_owned(),
        success_url: "https://app.test/teams/7/billing/return".to_owned(),
        customer_email: "owner@example.com".to_owned(),
        team_id: 7,
    }
}

async fn call_operation(billing: &dyn BillingProvider, operation: BillingOperation) -> laravel::Result<()> {
    match operation {
        BillingOperation::CreateCheckout => billing.create_checkout(checkout_request()).await.map(|_| ()),
        BillingOperation::CustomerPortal => billing.customer_portal("cust_123").await.map(|_| ()),
        BillingOperation::CancelSubscription => billing.cancel_subscription("sub_123").await,
        BillingOperation::RecentInvoices => billing.recent_invoices("cust_123", 3).await.map(|_| ()),
        BillingOperation::UpdateCustomerEmail => billing.update_customer_email("cust_123", "new@example.com").await,
    }
}

fn assert_unavailable<T: std::fmt::Debug>(result: laravel::Result<T>, context: &str) -> laravel::Error {
    let error = match result {
        Ok(value) => panic!("{context}: expected 502 E_BILLING, got Ok({value:?})"),
        Err(error) => error,
    };

    assert_eq!(error.status(), 502, "{context}: status");
    assert_eq!(error.to_string(), "E_BILLING", "{context}: text");

    error
}

/// The logger belongs to the whole process, so this file has one test.
#[laravel::test(app = logging_app)]
async fn creem_failures_log_a_safe_warning_and_never_the_key(app: Application) -> laravel::Result<()> {
    let _ = fs::remove_dir_all(directory());
    fs::create_dir_all(directory())?;
    let logger = app.init_logging()?;
    let billing = app.resolve::<dyn BillingProvider>().await;
    let mut errors = Vec::new();

    {
        let http = client::fake()
            .with(
                "*/v1/customers/billing",
                json!({ "customer_portal_link": "https://creem.io/portal/xyz" }),
            )
            .prevent_stray_requests();
        let link = billing.customer_portal("cust_123").await?;

        assert_eq!(link, "https://creem.io/portal/xyz");
        http.assert_sent_count(1);
    }

    {
        let body = json!({
            "error": "Internal Server Error",
            "message": ["try later"],
            "trace_id": "trace_500",
            "extra": "creem-secret-body",
        });
        let http = client::fake()
            .with("*", client::response().status(500).json(body))
            .prevent_stray_requests();

        for operation in ALL_OPERATIONS {
            let error = assert_unavailable(
                call_operation(&*billing, operation).await,
                &format!("500 {}", operation.name()),
            );
            errors.push(error.to_string());
        }

        // The package retries the GET of recent_invoices three times.
        http.assert_sent_count(7);
    }

    {
        let unauthorized = client::response()
            .status(401)
            .body("bad key creem_test_key creem-secret-body owner@example.com");
        let http = client::fake().with("*", unauthorized).prevent_stray_requests();

        let error = assert_unavailable(billing.customer_portal("cust_123").await, "401 customer_portal");
        errors.push(error.to_string());

        let response = app.get("/api/test/billing/portal").await;
        response.assert_status(502);
        assert_eq!(
            response.json(),
            json!({ "success": false, "message": "E_BILLING", "status": 502 })
        );
        let text = response.text().to_owned();
        for needle in ["creem_test_key", "creem-secret-body", "owner@example.com"] {
            assert!(!text.contains(needle), "the route body contains `{needle}`");
        }
        http.assert_sent_count(2);
    }

    {
        let http = client::fake()
            .with("*", client::failed_connection())
            .prevent_stray_requests();
        let error = assert_unavailable(
            billing.customer_portal("cust_123").await,
            "connection failure customer_portal",
        );
        errors.push(error.to_string());
        http.assert_sent_count(1);
    }

    drop(logger);
    let lines = read_log_lines();
    let _ = fs::remove_dir_all(directory());

    let warnings: Vec<&Value> = lines
        .iter()
        .filter(|line| line["message"] == "Creem request failed")
        .collect();
    assert_eq!(
        warnings.len(),
        8,
        "expected eight Creem request failed warnings in {lines:?}"
    );

    for warning in &warnings {
        assert_eq!(warning["level"], "warning");
        let fields = warning["fields"]
            .as_object()
            .unwrap_or_else(|| panic!("warning without a fields object: {warning:?}"));
        for key in fields.keys() {
            assert!(
                ["operation", "status", "trace_id"].contains(&key.as_str()),
                "warning has an unexpected field `{key}`: {warning:?}"
            );
        }
    }

    for operation in ALL_OPERATIONS {
        let name = operation.name();
        let expected = json!({
            "operation": name,
            "status": 500,
            "trace_id": "trace_500",
        });
        let matching = warnings.iter().filter(|warning| warning["fields"] == expected).count();
        assert_eq!(matching, 1, "expected one 500 warning for {name} in {warnings:?}");
    }

    let unauthorized = warnings
        .iter()
        .filter(|warning| warning["fields"] == json!({ "operation": "customer_portal", "status": 401 }))
        .count();
    assert_eq!(unauthorized, 2, "expected two 401 warnings in {warnings:?}");

    let connection = warnings
        .iter()
        .filter(|warning| warning["fields"] == json!({ "operation": "customer_portal" }))
        .count();
    assert_eq!(connection, 1, "expected one connection warning in {warnings:?}");

    for line in &lines {
        let serialized = serde_json::to_string(line)?;
        for needle in [
            "creem_test_key",
            "creem-secret-body",
            "owner@example.com",
            "new@example.com",
        ] {
            assert!(
                !serialized.contains(needle),
                "log line contains `{needle}`: {serialized}"
            );
        }
    }

    for text in &errors {
        for needle in [
            "creem_test_key",
            "creem-secret-body",
            "owner@example.com",
            "new@example.com",
        ] {
            assert!(
                !text.contains(needle),
                "returned error text contains `{needle}`: {text}"
            );
        }
    }

    Ok(())
}
