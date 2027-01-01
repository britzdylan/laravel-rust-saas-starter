use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use app::http::codes;
use app::http::envelope::Failure;
use app::models::User;
use app::services::billing::{BillingOperation, BillingProvider, Checkout, CheckoutRequest, FakeBilling, Invoice};
use laravel::container::Inject;
use laravel::foundation::ApplicationBuilder;
use laravel::http::Method;
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_creem::CreemConfig;
use serde_json::{Value, json};

const KEY: &str = "creem_test_key";

const TEST_BASE: &str = "https://test-api.creem.io/v1";
const LIVE_BASE: &str = "https://api.creem.io/v1";

const ALL_OPERATIONS: [BillingOperation; 5] = [
    BillingOperation::CreateCheckout,
    BillingOperation::CustomerPortal,
    BillingOperation::CancelSubscription,
    BillingOperation::RecentInvoices,
    BillingOperation::UpdateCustomerEmail,
];

const BLANK_CREEM_ENV: [(&str, &str); 6] = [
    ("CREEM_API_KEY", ""),
    ("CREEM_WEBHOOK_SECRET", ""),
    ("CREEM_TEST_MODE", ""),
    ("CREEM_API_URL", ""),
    ("CREEM_TEST_API_URL", ""),
    ("CREEM_WEBHOOK_PATH", ""),
];

async fn billing_portal(billing: Inject<dyn BillingProvider>) -> laravel::Result<Json<Value>> {
    let url = billing.customer_portal("cust_123").await?;

    Ok(Json(json!({ "url": url })))
}

fn app_builder(overrides: &[(&str, String)]) -> ApplicationBuilder {
    let mut vars: Vec<(String, String)> = BLANK_CREEM_ENV
        .iter()
        .map(|&(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    vars.extend(overrides.iter().map(|(key, value)| ((*key).to_owned(), value.clone())));

    app::testing::configure().with_envs(vars).with_routing(|routing, _| {
        routing.api(|route| {
            route.get("/test/billing/portal", billing_portal);
        });
    })
}

fn app_with(overrides: &[(&str, &str)]) -> Application {
    let owned: Vec<(&str, String)> = overrides.iter().map(|&(key, value)| (key, value.to_owned())).collect();

    app_builder(&owned).create()
}

fn billing_app() -> Application {
    app_with(&[
        ("CREEM_API_KEY", KEY),
        ("CREEM_TEST_MODE", "true"),
        ("CREEM_WEBHOOK_SECRET", ""),
    ])
}

fn billing_live_app() -> Application {
    app_with(&[
        ("CREEM_API_KEY", KEY),
        ("CREEM_WEBHOOK_SECRET", "whsec_test_secret"),
        ("CREEM_TEST_MODE", "false"),
    ])
}

fn billing_default_mode_app() -> Application {
    app_with(&[("CREEM_API_KEY", KEY), ("CREEM_TEST_MODE", "")])
}

fn fresh_app() -> Application {
    app_with(&[])
}

fn empty_key_app() -> Application {
    app_with(&[("CREEM_API_KEY", "")])
}

fn spaces_key_app() -> Application {
    app_with(&[("CREEM_API_KEY", "   ")])
}

fn webhook_only_app() -> Application {
    app_with(&[
        ("CREEM_API_KEY", ""),
        ("CREEM_WEBHOOK_SECRET", "whsec_test_secret"),
        ("CREEM_TEST_MODE", "false"),
    ])
}

fn checkout_request() -> CheckoutRequest {
    CheckoutRequest {
        product_id: "prod_pro_monthly".to_owned(),
        success_url: "https://app.test/teams/7/billing/return".to_owned(),
        customer_email: "owner@example.com".to_owned(),
        team_id: 7,
    }
}

fn checkout_body() -> Value {
    json!({
        "product_id": "prod_pro_monthly",
        "success_url": "https://app.test/teams/7/billing/return",
        "customer": { "email": "owner@example.com" },
        "metadata": { "team_id": "7" },
    })
}

fn common_request(request: &Request) -> bool {
    request.header("x-api-key") == Some(KEY)
        && request.headers().get_all("x-api-key").iter().count() == 1
        && request.header("accept") == Some("application/json")
        && request.header("authorization").is_none()
        && !request.url().contains(KEY)
        && !String::from_utf8_lossy(request.body()).contains(KEY)
        && request
            .headers()
            .iter()
            .all(|(name, value)| name.as_str() == "x-api-key" || !value.to_str().is_ok_and(|text| text.contains(KEY)))
}

fn timestamp(milliseconds: i64) -> Timestamp {
    Timestamp::from_millisecond(milliseconds).expect("a valid timestamp")
}

fn invoice(id: &str, description: Option<&str>, amount: i64, milliseconds: i64) -> Invoice {
    Invoice {
        id: id.to_owned(),
        description: description.map(str::to_owned),
        amount,
        currency: "USD".to_owned(),
        status: "paid".to_owned(),
        created_at: timestamp(milliseconds),
    }
}

fn transaction_page(items: Vec<Value>) -> Value {
    let total = items.len();
    json!({
        "items": items,
        "pagination": {
            "total_records": total,
            "total_pages": 1,
            "current_page": 1,
            "next_page": null,
            "prev_page": null,
        },
    })
}

fn assert_unavailable<T: std::fmt::Debug>(result: laravel::Result<T>, context: &str) -> laravel::Error {
    let error = match result {
        Ok(value) => panic!("{context}: expected 502 E_BILLING, got Ok({value:?})"),
        Err(error) => error,
    };

    assert_eq!(error.status(), 502, "{context}: status");
    assert_eq!(error.to_string(), "E_BILLING", "{context}: text");
    let failure = error
        .downcast_ref::<Failure>()
        .unwrap_or_else(|| panic!("{context}: the error has no envelope Failure"));
    assert_eq!(failure.0, codes::E_BILLING, "{context}: failure code");
    assert_eq!(failure.0.name(), "E_BILLING", "{context}: failure code name");
    assert!(
        !error.to_string().contains(KEY),
        "{context}: the error text contains the API key"
    );

    error
}

fn assert_envelope_failure(response: &laravel::testing::TestResponse) {
    response.assert_status(502);
    assert_eq!(
        response.json(),
        json!({ "success": false, "message": "E_BILLING", "status": 502 })
    );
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

async fn assert_all_operations_unavailable(billing: &dyn BillingProvider, context: &str) {
    for operation in ALL_OPERATIONS {
        let result = call_operation(billing, operation).await;

        let _ = assert_unavailable(result, &format!("{context}: {}", operation.name()));
    }
}

#[laravel::test(app = billing_app)]
async fn create_checkout_sends_the_contract_request_and_returns_the_checkout(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "test-api.creem.io/v1/checkouts",
            json!({
                "id": "ch_123",
                "mode": "test",
                "object": "checkout",
                "checkout_url": "https://creem.io/checkout/abc",
            }),
        )
        .prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    let checkout = billing.create_checkout(checkout_request()).await?;

    assert_eq!(
        checkout,
        Checkout {
            id: "ch_123".to_owned(),
            url: "https://creem.io/checkout/abc".to_owned(),
        }
    );
    assert!(!checkout.id.contains(KEY) && !checkout.url.contains(KEY));
    let expected_url = format!("{TEST_BASE}/checkouts");
    http.assert_sent_count(1);
    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == expected_url.as_str()
            && request.header("content-type") == Some("application/json")
            && request.data() == checkout_body()
            && common_request(request)
    });

    Ok(())
}

#[laravel::test(app = billing_live_app)]
async fn live_mode_sends_the_checkout_to_the_live_host(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "api.creem.io/v1/checkouts",
            json!({
                "id": "ch_123",
                "mode": "test",
                "object": "checkout",
                "checkout_url": "https://creem.io/checkout/abc",
            }),
        )
        .prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    let checkout = billing.create_checkout(checkout_request()).await?;

    assert_eq!(
        checkout,
        Checkout {
            id: "ch_123".to_owned(),
            url: "https://creem.io/checkout/abc".to_owned(),
        }
    );
    let expected_url = format!("{LIVE_BASE}/checkouts");
    http.assert_sent_count(1);
    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == expected_url.as_str()
            && request.header("content-type") == Some("application/json")
            && request.data() == checkout_body()
            && common_request(request)
    });
    http.assert_not_sent(|request| request.url().contains("test-api.creem.io"));

    Ok(())
}

#[laravel::test(app = billing_default_mode_app)]
async fn test_mode_is_the_default_host(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "test-api.creem.io/v1/checkouts",
            json!({
                "id": "ch_123",
                "mode": "test",
                "object": "checkout",
                "checkout_url": "https://creem.io/checkout/abc",
            }),
        )
        .prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    let checkout = billing.create_checkout(checkout_request()).await?;

    assert_eq!(
        checkout,
        Checkout {
            id: "ch_123".to_owned(),
            url: "https://creem.io/checkout/abc".to_owned(),
        }
    );
    let expected_url = format!("{TEST_BASE}/checkouts");
    http.assert_sent_count(1);
    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == expected_url.as_str()
            && request.header("content-type") == Some("application/json")
            && request.data() == checkout_body()
            && common_request(request)
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn customer_portal_posts_the_customer_id_and_returns_the_link(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "*/v1/customers/billing",
            json!({
                "customer_portal_link": "https://creem.io/portal/xyz",
                "expires_at": "2027-01-01T00:00:00Z",
            }),
        )
        .prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    let url = billing.customer_portal("cust_123").await?;

    assert_eq!(url, "https://creem.io/portal/xyz");
    assert!(!url.contains(KEY));
    let expected_url = format!("{TEST_BASE}/customers/billing");
    http.assert_sent_count(1);
    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == expected_url.as_str()
            && request.header("content-type") == Some("application/json")
            && request.data() == json!({ "customer_id": "cust_123" })
            && common_request(request)
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn cancel_subscription_posts_immediate_mode_to_the_encoded_path(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "*/v1/subscriptions/*/cancel",
            json!({
                "id": "sub_123",
                "mode": "test",
                "object": "subscription",
                "status": "canceled",
            }),
        )
        .prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    billing.cancel_subscription("sub_123").await?;
    billing.cancel_subscription("sub/123").await?;

    let first = format!("{TEST_BASE}/subscriptions/sub_123/cancel");
    let second = format!("{TEST_BASE}/subscriptions/sub%2F123/cancel");
    http.assert_sent_count(2);
    let sent = http.sent();
    assert_eq!(sent[0].url(), first.as_str());
    assert_eq!(sent[1].url(), second.as_str());
    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == first.as_str()
            && request.header("content-type") == Some("application/json")
            && request.data() == json!({ "mode": "immediate" })
            && common_request(request)
    });
    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == second.as_str()
            && request.header("content-type") == Some("application/json")
            && request.data() == json!({ "mode": "immediate" })
            && common_request(request)
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn recent_invoices_gets_the_transactions_page_and_maps_each_invoice_using_milliseconds(
    app: Application,
) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "*/v1/transactions/search*",
            json!({
                "items": [
                    {
                        "id": "t2",
                        "mode": "test",
                        "object": "transaction",
                        "description": "Pro yearly",
                        "amount": 12000,
                        "currency": "USD",
                        "type": "payment",
                        "status": "paid",
                        "created_at": 1767225600000i64,
                    },
                    {
                        "id": "t1",
                        "mode": "test",
                        "object": "transaction",
                        "description": "Pro monthly",
                        "amount": 1000,
                        "currency": "USD",
                        "type": "payment",
                        "status": "paid",
                        "created_at": 1767139200000i64,
                    },
                ],
                "pagination": {
                    "total_records": 2,
                    "total_pages": 1,
                    "current_page": 1,
                    "next_page": null,
                    "prev_page": null,
                },
            }),
        )
        .prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    let invoices = billing.recent_invoices("cust_123", 3).await?;

    assert_eq!(
        invoices,
        vec![
            invoice("t2", Some("Pro yearly"), 12000, 1_767_225_600_000),
            invoice("t1", Some("Pro monthly"), 1000, 1_767_139_200_000),
        ]
    );
    let expected_url = format!("{TEST_BASE}/transactions/search?customer_id=cust_123&page_number=1&page_size=3");
    http.assert_sent_count(1);
    http.assert_sent(|request| {
        request.method() == Method::GET
            && request.url() == expected_url.as_str()
            && request.data() == Value::Null
            && request.body().is_empty()
            && common_request(request)
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn recent_invoices_accepts_a_transaction_without_a_description(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "*/v1/transactions/search*",
            transaction_page(vec![json!({
                "id": "t1",
                "mode": "test",
                "object": "transaction",
                "amount": 1000,
                "currency": "USD",
                "type": "invoice",
                "status": "paid",
                "created_at": 1767139200000i64,
            })]),
        )
        .prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    let invoices = billing.recent_invoices("cust_123", 3).await?;

    assert_eq!(invoices, vec![invoice("t1", None, 1000, 1_767_139_200_000)]);
    let expected_url = format!("{TEST_BASE}/transactions/search?customer_id=cust_123&page_number=1&page_size=3");
    http.assert_sent_count(1);
    http.assert_sent(|request| {
        request.method() == Method::GET
            && request.url() == expected_url.as_str()
            && request.data() == Value::Null
            && request.body().is_empty()
            && common_request(request)
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn update_customer_email_patches_the_customer(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "test-api.creem.io/v1/customers",
            json!({
                "id": "cust_123",
                "mode": "test",
                "object": "customer",
                "email": "new@example.com",
            }),
        )
        .prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    billing.update_customer_email("cust_123", "new@example.com").await?;

    let expected_url = format!("{TEST_BASE}/customers");
    http.assert_sent_count(1);
    http.assert_sent(|request| {
        request.method() == Method::PATCH
            && request.url() == expected_url.as_str()
            && request.header("content-type") == Some("application/json")
            && request.data() == json!({ "customer_id": "cust_123", "email": "new@example.com" })
            && common_request(request)
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_non_success_status_is_ebilling_for_every_operation(app: Application) -> laravel::Result<()> {
    let billing = app.resolve::<dyn BillingProvider>().await;

    for status in [401u16, 404, 422] {
        let http = client::fake()
            .with("*", client::response().status(status))
            .prevent_stray_requests();

        assert_all_operations_unavailable(&*billing, &format!("status {status}")).await;

        http.assert_sent_count(5);
    }

    let http = client::fake()
        .with("*", client::response().status(500))
        .prevent_stray_requests();

    assert_all_operations_unavailable(&*billing, "status 500").await;

    // The package retries the GET of recent_invoices three times.
    http.assert_sent_count(7);
    drop(http);

    let http = client::fake()
        .with(
            "*",
            client::response()
                .status(500)
                .body("Creem error creem-secret-body owner@example.com"),
        )
        .prevent_stray_requests();
    let response = app.get("/api/test/billing/portal").await;

    assert_envelope_failure(&response);
    let text = response.text().to_owned();
    for needle in ["creem-secret-body", "owner@example.com", KEY] {
        assert!(!text.contains(needle), "the route body contains `{needle}`");
    }
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_transport_failure_or_bad_response_is_ebilling(app: Application) -> laravel::Result<()> {
    let billing = app.resolve::<dyn BillingProvider>().await;

    {
        let http = client::fake()
            .with("*", client::failed_connection())
            .prevent_stray_requests();

        assert_all_operations_unavailable(&*billing, "connection failure").await;

        // The package retries the GET of recent_invoices three times.
        http.assert_sent_count(7);
    }

    {
        let http = client::fake()
            .with("*", client::response().status(200).body("not json"))
            .prevent_stray_requests();
        let error = assert_unavailable(
            billing.customer_portal("cust_123").await,
            "customer_portal with a body that is not JSON",
        );

        assert!(!error.to_string().contains("not json"));
        http.assert_sent_count(1);
    }

    {
        let http = client::fake()
            .with(
                "*/v1/customers/billing",
                client::response()
                    .status(200)
                    .json(json!({ "expires_at": "2027-01-01T00:00:00Z" })),
            )
            .prevent_stray_requests();
        let error = assert_unavailable(
            billing.customer_portal("cust_123").await,
            "customer_portal without a portal link",
        );

        assert!(!error.to_string().contains("expires_at"));
        http.assert_sent_count(1);
    }

    {
        let http = client::fake()
            .with(
                "*/v1/checkouts",
                client::response().status(200).json(json!({
                    "mode": "test",
                    "object": "checkout",
                    "checkout_url": "https://creem.io/checkout/abc",
                })),
            )
            .prevent_stray_requests();
        let error = assert_unavailable(
            billing.create_checkout(checkout_request()).await,
            "create_checkout without an id",
        );

        assert!(!error.to_string().contains("checkout_url"));
        http.assert_sent_count(1);
    }

    {
        let http = client::fake()
            .with(
                "*/v1/checkouts",
                client::response().status(200).json(json!({
                    "id": "ch_123",
                    "mode": "test",
                    "object": "checkout",
                })),
            )
            .prevent_stray_requests();
        let error = assert_unavailable(
            billing.create_checkout(checkout_request()).await,
            "create_checkout without a checkout_url",
        );

        assert!(!error.to_string().contains("ch_123"));
        http.assert_sent_count(1);
    }

    {
        let missing_currency = json!({
            "id": "t1",
            "mode": "test",
            "object": "transaction",
            "description": "Pro monthly",
            "amount": 1000,
            "type": "payment",
            "status": "paid",
            "created_at": 1767139200000i64,
        });
        let http = client::fake()
            .with("*/v1/transactions/search*", transaction_page(vec![missing_currency]))
            .prevent_stray_requests();
        let error = assert_unavailable(
            billing.recent_invoices("cust_123", 3).await,
            "recent_invoices without a currency",
        );

        assert!(!error.to_string().contains("Pro monthly"));
        http.assert_sent_count(1);
    }

    {
        let bad_timestamp = json!({
            "id": "t1",
            "mode": "test",
            "object": "transaction",
            "description": "Pro monthly",
            "amount": 1000,
            "currency": "USD",
            "type": "payment",
            "status": "paid",
            "created_at": "2024-10-12T11:58:47.109Z",
        });
        let http = client::fake()
            .with("*/v1/transactions/search*", transaction_page(vec![bad_timestamp]))
            .prevent_stray_requests();
        let error = assert_unavailable(
            billing.recent_invoices("cust_123", 3).await,
            "recent_invoices with a string created_at",
        );

        assert!(!error.to_string().contains("2024-10-12"));
        http.assert_sent_count(1);
    }

    {
        let too_large = json!({
            "id": "t1",
            "mode": "test",
            "object": "transaction",
            "description": "Pro monthly",
            "amount": 9223372036854775808u64,
            "currency": "USD",
            "type": "payment",
            "status": "paid",
            "created_at": 1767139200000i64,
        });
        let http = client::fake()
            .with("*/v1/transactions/search*", transaction_page(vec![too_large]))
            .prevent_stray_requests();
        let error = assert_unavailable(
            billing.recent_invoices("cust_123", 3).await,
            "recent_invoices with an amount that does not fit i64",
        );

        assert!(!error.to_string().contains("9223372036854775808"));
        http.assert_sent_count(1);
    }

    Ok(())
}

#[laravel::test(app = empty_key_app)]
async fn an_empty_key_makes_every_operation_unavailable_without_a_request(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    assert_all_operations_unavailable(&*billing, "empty key").await;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = fresh_app)]
async fn an_unset_key_makes_every_operation_unavailable_without_a_request(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    assert_all_operations_unavailable(&*billing, "unset key").await;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = spaces_key_app)]
async fn a_spaces_only_key_makes_every_operation_unavailable_without_a_request(
    app: Application,
) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let billing = app.resolve::<dyn BillingProvider>().await;

    assert_all_operations_unavailable(&*billing, "spaces-only key").await;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_default_fake_answers_every_operation_and_records_them(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();

    let fresh = FakeBilling::new();
    let default_checkout = Checkout {
        id: "ch_fake".to_owned(),
        url: "https://creem.test/checkout".to_owned(),
    };
    assert_eq!(fresh.create_checkout(checkout_request()).await?, default_checkout);
    assert_eq!(fresh.customer_portal("cust_123").await?, "https://creem.test/portal");
    fresh.cancel_subscription("sub_123").await?;
    fresh.update_customer_email("cust_123", "new@example.com").await?;
    assert!(fresh.recent_invoices("cust_123", 3).await?.is_empty());
    assert_eq!(fresh.checkout_requests(), vec![checkout_request()]);
    assert_eq!(fresh.portal_requests(), vec!["cust_123".to_owned()]);
    assert_eq!(fresh.cancellations(), vec!["sub_123".to_owned()]);
    assert_eq!(fresh.invoice_requests(), vec![("cust_123".to_owned(), 3)]);
    assert_eq!(
        fresh.email_updates(),
        vec![("cust_123".to_owned(), "new@example.com".to_owned())]
    );

    let defaulted = FakeBilling::default();
    assert_eq!(
        defaulted.create_checkout(checkout_request()).await?,
        Checkout {
            id: "ch_fake".to_owned(),
            url: "https://creem.test/checkout".to_owned(),
        }
    );
    assert_eq!(
        defaulted.customer_portal("cust_123").await?,
        "https://creem.test/portal"
    );
    defaulted.cancel_subscription("sub_123").await?;
    defaulted.update_customer_email("cust_123", "new@example.com").await?;
    assert!(defaulted.recent_invoices("cust_123", 3).await?.is_empty());

    let fake = Arc::new(FakeBilling::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>);
    let billing = app.resolve::<dyn BillingProvider>().await;

    assert_eq!(billing.create_checkout(checkout_request()).await?, default_checkout);
    assert_eq!(billing.customer_portal("cust_123").await?, "https://creem.test/portal");
    billing.cancel_subscription("sub_123").await?;
    assert!(billing.recent_invoices("cust_123", 3).await?.is_empty());
    billing.update_customer_email("cust_123", "new@example.com").await?;

    let response = app.get("/api/test/billing/portal").await;
    response.assert_ok();
    assert_eq!(response.json(), json!({ "url": "https://creem.test/portal" }));

    assert_eq!(fake.checkout_requests(), vec![checkout_request()]);
    assert_eq!(
        fake.portal_requests(),
        vec!["cust_123".to_owned(), "cust_123".to_owned()]
    );
    assert_eq!(fake.cancellations(), vec!["sub_123".to_owned()]);
    assert_eq!(fake.invoice_requests(), vec![("cust_123".to_owned(), 3)]);
    assert_eq!(
        fake.email_updates(),
        vec![("cust_123".to_owned(), "new@example.com".to_owned())]
    );
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_fake_builders_set_results_and_record_each_call_in_order(_app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let configured_invoice = invoice("inv_1", Some("Pro monthly"), 1000, 1_767_139_200_000);
    let fake = FakeBilling::new()
        .checkout("ch_2", "https://creem.test/checkout/2")
        .portal("https://creem.test/portal/2")
        .invoices(vec![configured_invoice.clone()]);

    let checkout = Checkout {
        id: "ch_2".to_owned(),
        url: "https://creem.test/checkout/2".to_owned(),
    };
    let first_request = CheckoutRequest {
        product_id: "prod_first".to_owned(),
        success_url: "https://app.test/first".to_owned(),
        customer_email: "first@example.com".to_owned(),
        team_id: 7,
    };
    let second_request = CheckoutRequest {
        product_id: "prod_second".to_owned(),
        success_url: "https://app.test/second".to_owned(),
        customer_email: "second@example.com".to_owned(),
        team_id: 8,
    };

    assert_eq!(fake.create_checkout(first_request.clone()).await?, checkout);
    assert_eq!(fake.create_checkout(second_request.clone()).await?, checkout);
    assert_eq!(fake.customer_portal("cust_1").await?, "https://creem.test/portal/2");
    assert_eq!(fake.customer_portal("cust_2").await?, "https://creem.test/portal/2");
    fake.cancel_subscription("sub_1").await?;
    fake.cancel_subscription("sub_2").await?;
    assert_eq!(
        fake.recent_invoices("cust_1", 1).await?,
        vec![configured_invoice.clone()]
    );
    assert_eq!(
        fake.recent_invoices("cust_2", 2).await?,
        vec![configured_invoice.clone()]
    );
    fake.update_customer_email("cust_1", "one@example.com").await?;
    fake.update_customer_email("cust_2", "two@example.com").await?;

    assert_eq!(fake.checkout_requests(), vec![first_request, second_request]);
    assert_eq!(fake.portal_requests(), vec!["cust_1".to_owned(), "cust_2".to_owned()]);
    assert_eq!(fake.cancellations(), vec!["sub_1".to_owned(), "sub_2".to_owned()]);
    assert_eq!(
        fake.invoice_requests(),
        vec![("cust_1".to_owned(), 1), ("cust_2".to_owned(), 2)]
    );
    assert_eq!(
        fake.email_updates(),
        vec![
            ("cust_1".to_owned(), "one@example.com".to_owned()),
            ("cust_2".to_owned(), "two@example.com".to_owned()),
        ]
    );
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_fake_can_fail_only_the_selected_operations(_app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let fake = FakeBilling::new()
        .fail(BillingOperation::RecentInvoices)
        .fail(BillingOperation::CancelSubscription)
        .fail(BillingOperation::RecentInvoices);

    let invoices_error = fake.recent_invoices("cust_123", 3).await;
    let _ = assert_unavailable(invoices_error, "fake recent_invoices");
    let cancel_error = fake.cancel_subscription("sub_123").await;
    let _ = assert_unavailable(cancel_error, "fake cancel_subscription");

    assert_eq!(
        fake.create_checkout(checkout_request()).await?,
        Checkout {
            id: "ch_fake".to_owned(),
            url: "https://creem.test/checkout".to_owned(),
        }
    );
    assert_eq!(fake.customer_portal("cust_123").await?, "https://creem.test/portal");
    fake.update_customer_email("cust_123", "new@example.com").await?;

    assert_eq!(fake.invoice_requests(), vec![("cust_123".to_owned(), 3)]);
    assert_eq!(fake.cancellations(), vec!["sub_123".to_owned()]);
    assert_eq!(fake.checkout_requests(), vec![checkout_request()]);
    assert_eq!(fake.portal_requests(), vec!["cust_123".to_owned()]);
    assert_eq!(
        fake.email_updates(),
        vec![("cust_123".to_owned(), "new@example.com".to_owned())]
    );
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn swapping_the_fake_uses_it_without_changing_billing_enabled(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let fake = Arc::new(FakeBilling::new().portal("https://creem.test/portal/swapped"));
    let creem = app.resolve::<laravel_creem::Creem>().await;
    assert!(creem.is_configured());

    app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>);

    let response = app.get("/api/test/billing/portal").await;
    response.assert_ok();
    assert_eq!(response.json(), json!({ "url": "https://creem.test/portal/swapped" }));
    assert_eq!(fake.portal_requests(), vec!["cust_123".to_owned()]);
    http.assert_nothing_sent();

    let login = app.get("/login").await;
    login.assert_ok();
    login.assert_inertia().equals("billing_enabled", true);
    assert!(app.resolve::<laravel_creem::Creem>().await.is_configured());

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_failing_checkout_does_not_fail_the_portal_route(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let fake = Arc::new(FakeBilling::new().fail(BillingOperation::CreateCheckout));

    app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>);
    let billing = app.resolve::<dyn BillingProvider>().await;

    let response = app.get("/api/test/billing/portal").await;
    response.assert_ok();
    assert_eq!(response.json(), json!({ "url": "https://creem.test/portal" }));

    let error = assert_unavailable(billing.create_checkout(checkout_request()).await, "fake checkout");

    assert_eq!(error.to_string(), "E_BILLING");
    assert_eq!(fake.portal_requests(), vec!["cust_123".to_owned()]);
    assert_eq!(fake.checkout_requests(), vec![checkout_request()]);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = fresh_app)]
async fn a_fresh_app_starts_without_a_key_and_billing_is_off(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let response = app.get("/login").await;

    response.assert_ok();
    response.assert_inertia().equals("billing_enabled", false);
    let creem = app.resolve::<laravel_creem::Creem>().await;
    assert!(!creem.is_configured());
    let config = app.config().section::<CreemConfig>();
    let default = config.profiles.get("default").expect("the default profile");
    assert_eq!(default.api_key, None);
    let billing = app.resolve::<dyn BillingProvider>().await;
    assert_all_operations_unavailable(&*billing, "fresh app").await;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = empty_key_app)]
async fn an_empty_key_keeps_billing_off(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let response = app.get("/login").await;

    response.assert_ok();
    response.assert_inertia().equals("billing_enabled", false);
    let creem = app.resolve::<laravel_creem::Creem>().await;
    assert!(!creem.is_configured());
    let config = app.config().section::<CreemConfig>();
    let default = config.profiles.get("default").expect("the default profile");
    assert_eq!(default.api_key, None);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = spaces_key_app)]
async fn a_blank_key_keeps_billing_off(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let response = app.get("/login").await;

    response.assert_ok();
    response.assert_inertia().equals("billing_enabled", false);
    let creem = app.resolve::<laravel_creem::Creem>().await;
    assert!(!creem.is_configured());
    let config = app.config().section::<CreemConfig>();
    let default = config.profiles.get("default").expect("the default profile");
    assert_eq!(default.api_key, None);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = fresh_app)]
async fn a_page_still_answers_when_billing_is_off_and_a_provider_call_fails(app: Application) -> laravel::Result<()> {
    let http = client::fake().prevent_stray_requests();
    let page = app.get("/login").await;
    page.assert_ok();
    page.assert_inertia().equals("billing_enabled", false);

    let billing = app.resolve::<dyn BillingProvider>().await;
    assert_all_operations_unavailable(&*billing, "billing off").await;
    http.assert_nothing_sent();

    app.get("/login").await.assert_ok();

    Ok(())
}

#[laravel::test(app = billing_live_app)]
async fn a_key_turns_billing_on_and_reads_the_settings(app: Application) -> laravel::Result<()> {
    let config = app.config().section::<CreemConfig>();
    let default = config.profiles.get("default").expect("the default profile");
    assert_eq!(default.api_key.as_deref(), Some(KEY));
    assert_eq!(default.webhook_secret.as_deref(), Some("whsec_test_secret"));
    assert!(!default.test_mode);

    let creem = app.resolve::<laravel_creem::Creem>().await;
    assert!(creem.is_configured());

    let login = app.get("/login").await;
    login.assert_ok();
    login.assert_inertia().equals("billing_enabled", true);

    let user = User::factory().create().await?;
    let user = User::find_or_fail(user.id).await?;
    let team_id = user
        .current_team_id
        .ok_or_else(|| laravel::Error::msg("the user has no current team"))?;
    let dashboard = app.get(format!("/teams/{team_id}/dashboard")).acting_as(&user).await;
    dashboard.assert_ok();
    dashboard.assert_inertia().equals("billing_enabled", true);

    Ok(())
}

#[laravel::test(app = billing_default_mode_app)]
async fn test_mode_is_true_when_the_setting_is_missing(app: Application) -> laravel::Result<()> {
    let config = app.config().section::<CreemConfig>();
    let default = config.profiles.get("default").expect("the default profile");
    assert_eq!(default.api_key.as_deref(), Some(KEY));
    assert!(default.test_mode);

    let login = app.get("/login").await;
    login.assert_ok();
    login.assert_inertia().equals("billing_enabled", true);

    Ok(())
}

#[laravel::test(app = webhook_only_app)]
async fn webhook_secret_and_test_mode_do_not_turn_billing_on(app: Application) -> laravel::Result<()> {
    let config = app.config().section::<CreemConfig>();
    let default = config.profiles.get("default").expect("the default profile");
    assert_eq!(default.api_key, None);
    assert_eq!(default.webhook_secret.as_deref(), Some("whsec_test_secret"));
    assert!(!default.test_mode);

    let response = app.get("/login").await;
    response.assert_ok();
    response.assert_inertia().equals("billing_enabled", false);
    assert!(!app.resolve::<laravel_creem::Creem>().await.is_configured());

    Ok(())
}

#[test]
fn the_example_env_files_document_the_creem_settings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));

    for (file, test_mode) in [(".env.example", "true"), (".env.production.example", "false")] {
        let contents =
            fs::read_to_string(root.join(file)).unwrap_or_else(|error| panic!("could not read {file}: {error}"));
        let lines: Vec<&str> = contents.lines().map(str::trim).collect();

        for expected in [
            "CREEM_API_KEY=".to_owned(),
            "CREEM_WEBHOOK_SECRET=".to_owned(),
            format!("CREEM_TEST_MODE={test_mode}"),
            "CREEM_WEBHOOK_PATH=/api/billing/webhook".to_owned(),
        ] {
            assert!(
                lines.iter().any(|line| *line == expected),
                "{file} is missing `{expected}`"
            );
        }
        assert!(
            lines.contains(&"# An empty CREEM_API_KEY turns billing off."),
            "{file} is missing the billing-off comment"
        );
        for key in [
            "CREEM_PRODUCT_ID_PRO_MONTHLY",
            "CREEM_PRODUCT_ID_PRO_YEARLY",
            "CREEM_PRODUCT_ID_BUSINESS_MONTHLY",
            "CREEM_PRODUCT_ID_BUSINESS_YEARLY",
        ] {
            let prefix = format!("{key}=");
            assert!(
                lines.iter().any(|line| line.starts_with(&prefix)),
                "{file} is missing `{key}`"
            );
        }
    }
}

#[test]
fn the_api_key_is_read_only_in_the_package_and_the_billing_adapter_has_no_http_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = rust_files(&root.join("src"));
    assert!(!files.is_empty(), "no Rust files under src/");

    for path in &files {
        let source = fs::read_to_string(path).expect("read a Rust file under src/");
        for needle in ["CREEM_API_KEY", "CREEM_WEBHOOK_SECRET", "CREEM_TEST_MODE"] {
            assert!(
                !source.contains(needle),
                "{} contains `{needle}`",
                path.strip_prefix(root).unwrap().display()
            );
        }
    }

    let package_lib = root.join("packages/laravel-creem/src/lib.rs");
    let package = fs::read_to_string(&package_lib).expect("packages/laravel-creem/src/lib.rs should be readable");
    assert!(
        package.contains("CREEM_API_KEY"),
        "the package does not read CREEM_API_KEY"
    );

    let adapter_path = root.join("src/services/creem.rs");
    let adapter = fs::read_to_string(&adapter_path)
        .unwrap_or_else(|error| panic!("could not read src/services/creem.rs: {error}"));
    for needle in [
        "laravel::http",
        "x-api-key",
        "creem.io",
        ".header(",
        ".base_url(",
        ".timeout(",
    ] {
        assert!(!adapter.contains(needle), "src/services/creem.rs contains `{needle}`");
    }

    for path in rust_files(&root.join("src/config")) {
        let source = fs::read_to_string(&path).expect("read a config file");
        assert!(
            !source.contains("pub struct Creem"),
            "{} defines a Creem config section",
            path.strip_prefix(root).unwrap().display()
        );
    }
}

fn rust_files(directory: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let entries =
        fs::read_dir(directory).unwrap_or_else(|error| panic!("could not read {}: {error}", directory.display()));
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            found.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    found
}

#[laravel::test]
async fn the_package_timeout_is_ten_seconds() {
    let blank = app_with(&[]);
    assert_eq!(blank.config().section::<CreemConfig>().timeout, Duration::from_secs(10));

    let keyed = app_with(&[("CREEM_API_KEY", KEY)]);
    assert_eq!(keyed.config().section::<CreemConfig>().timeout, Duration::from_secs(10));
}

#[laravel::test]
async fn a_stalled_creem_request_times_out_as_ebilling() -> laravel::Result<()> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let test_api_url = format!("http://127.0.0.1:{port}/v1");
    let app = app_builder(&[
        ("CREEM_API_KEY", KEY.to_owned()),
        ("CREEM_TEST_MODE", "true".to_owned()),
        ("CREEM_TEST_API_URL", test_api_url),
    ])
    .with_config(|config, _| {
        config.section_mut::<CreemConfig>().timeout = 100.milliseconds().into();
    })
    .create();
    let billing = app.resolve::<dyn BillingProvider>().await;

    let start = Instant::now();
    let outcome = app
        .scope(async move || tokio::time::timeout(Duration::from_secs(3), billing.customer_portal("cust_123")).await)
        .await;
    let elapsed = start.elapsed();

    let result = outcome.expect("the request did not hang past the 3-second outer timeout");
    let error = assert_unavailable(result, "stalled request");
    assert!(
        elapsed >= Duration::from_millis(50),
        "the request returned before the configured timeout could fire: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_secs(3),
        "the request took too long: {elapsed:?}"
    );
    assert!(!error.to_string().contains(KEY));
    drop(listener);

    Ok(())
}
