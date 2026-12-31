use std::fs;
use std::path::Path;
use std::sync::Arc;

use app::config::services::Creem;
use app::http::codes;
use app::http::envelope::Failure;
use app::models::User;
use app::services::billing::{BillingOperation, BillingProvider, Checkout, CheckoutRequest, FakeBilling, Invoice};
use laravel::http::Method;
use laravel::http::client;
use laravel::prelude::Json;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

const KEY: &str = "creem_test_key";

fn routing(routing: &mut laravel::routing::Routing, _: &laravel::config::Config) {
    routing.api(|route| {
        route.get("/test/billing/portal", billing_portal);
    });
}

async fn billing_portal(billing: Inject<dyn BillingProvider>) -> laravel::Result<Json<Value>> {
    let url = billing.customer_portal("cust_123").await?;

    Ok(Json(json!({ "url": url })))
}

fn billing_app() -> Application {
    app::testing::configure()
        .with_envs([("CREEM_API_KEY", KEY), ("CREEM_TEST_MODE", "true")])
        .with_routing(routing)
        .create()
}

fn billing_live_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("CREEM_API_KEY", KEY),
            ("CREEM_WEBHOOK_SECRET", "whsec_test_secret"),
            ("CREEM_TEST_MODE", "false"),
        ])
        .with_routing(routing)
        .create()
}

fn billing_default_mode_app() -> Application {
    app::testing::configure()
        .with_env("CREEM_API_KEY", KEY)
        .with_routing(routing)
        .create()
}

fn billing_unset_app() -> Application {
    app::testing::configure().with_routing(routing).create()
}

fn billing_empty_key_app() -> Application {
    app::testing::configure()
        .with_env("CREEM_API_KEY", "")
        .with_routing(routing)
        .create()
}

fn billing_blank_key_app() -> Application {
    app::testing::configure()
        .with_env("CREEM_API_KEY", "   ")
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

fn assert_common(request: &laravel::http::client::Request) {
    assert_eq!(request.header("x-api-key"), Some(KEY));
    assert_eq!(request.header("accept"), Some("application/json"));
    assert_eq!(
        request.headers().get_all("x-api-key").iter().count(),
        1,
        "x-api-key must be sent once"
    );
    assert!(!request.url().contains(KEY), "the key is in the URL: {}", request.url());
    assert!(
        !String::from_utf8_lossy(request.body()).contains(KEY),
        "the key is in the body"
    );
    for (name, value) in request.headers() {
        if name.as_str() == "x-api-key" {
            continue;
        }
        assert!(
            !value.to_str().unwrap_or("").contains(KEY),
            "the key is in header {name}"
        );
    }
}

async fn assert_all_operations_unavailable(app: &Application) {
    let billing = app.resolve::<dyn BillingProvider>().await;
    assert_billing_error(billing.create_checkout(checkout_request()).await);
    assert_billing_error(billing.customer_portal("cust_123").await);
    assert_billing_error(billing.cancel_subscription("sub_123").await);
    assert_billing_error(billing.recent_invoices("cust_123", 3).await);
    assert_billing_error(billing.update_customer_email("cust_123", "new@example.com").await);
}

#[laravel::test(app = billing_app)]
async fn create_checkout_sends_the_contract_request_and_returns_the_checkout(app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "test-api.creem.io/v1/checkouts",
        client::response()
            .status(200)
            .json(json!({ "id": "ch_123", "checkout_url": "https://creem.io/checkout/abc" })),
    );
    let billing = app.resolve::<dyn BillingProvider>().await;

    let checkout = billing.create_checkout(checkout_request()).await?;
    assert_eq!(
        checkout,
        Checkout {
            id: "ch_123".to_owned(),
            url: "https://creem.io/checkout/abc".to_owned(),
        }
    );

    let sent = http.sent();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request.method(), &Method::POST);
    assert_eq!(request.url(), "https://test-api.creem.io/v1/checkouts");
    assert_common(request);
    assert_eq!(
        request.data(),
        json!({
            "product_id": "prod_pro_monthly",
            "success_url": "https://app.test/teams/7/billing/return",
            "customer": { "email": "owner@example.com" },
            "metadata": { "team_id": "7" },
        })
    );
    assert!(!serde_json::to_string(&checkout)?.contains(KEY));

    Ok(())
}

#[laravel::test(app = billing_live_app)]
async fn live_mode_sends_the_checkout_to_the_live_host(app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "api.creem.io/v1/checkouts",
        client::response()
            .status(200)
            .json(json!({ "id": "ch_live", "checkout_url": "https://creem.io/checkout/live" })),
    );
    let billing = app.resolve::<dyn BillingProvider>().await;

    billing.create_checkout(checkout_request()).await?;

    let sent = http.sent();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request.method(), &Method::POST);
    assert_eq!(request.url(), "https://api.creem.io/v1/checkouts");
    assert_common(request);
    assert_eq!(
        request.data(),
        json!({
            "product_id": "prod_pro_monthly",
            "success_url": "https://app.test/teams/7/billing/return",
            "customer": { "email": "owner@example.com" },
            "metadata": { "team_id": "7" },
        })
    );

    Ok(())
}

#[laravel::test(app = billing_default_mode_app)]
async fn test_mode_is_the_default_host(app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "test-api.creem.io/v1/checkouts",
        client::response()
            .status(200)
            .json(json!({ "id": "ch_test", "checkout_url": "https://creem.io/checkout/test" })),
    );
    let billing = app.resolve::<dyn BillingProvider>().await;

    billing.create_checkout(checkout_request()).await?;

    let sent = http.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url(), "https://test-api.creem.io/v1/checkouts");
    assert_common(&sent[0]);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn customer_portal_posts_the_customer_id_and_returns_the_link(app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "*/v1/customers/billing",
        client::response().status(200).json(json!({
            "customer_portal_link": "https://creem.io/portal/xyz",
            "expires_at": "2027-01-01T00:00:00Z",
        })),
    );
    let billing = app.resolve::<dyn BillingProvider>().await;

    let url = billing.customer_portal("cust_123").await?;
    assert_eq!(url, "https://creem.io/portal/xyz");

    let sent = http.sent();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request.method(), &Method::POST);
    assert_eq!(request.url(), "https://test-api.creem.io/v1/customers/billing");
    assert_common(request);
    assert_eq!(request.data(), json!({ "customer_id": "cust_123" }));

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn cancel_subscription_posts_immediate_mode_to_the_encoded_path(app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "*/v1/subscriptions/*/cancel",
        client::response().status(200).json(json!({})),
    );
    let billing = app.resolve::<dyn BillingProvider>().await;

    billing.cancel_subscription("sub_123").await?;
    billing.cancel_subscription("sub/123").await?;

    let sent = http.sent();
    assert_eq!(sent.len(), 2);
    let first = &sent[0];
    assert_eq!(first.method(), &Method::POST);
    assert_eq!(first.url(), "https://test-api.creem.io/v1/subscriptions/sub_123/cancel");
    assert_common(first);
    assert_eq!(first.data(), json!({ "mode": "immediate" }));

    let second = &sent[1];
    assert_eq!(second.method(), &Method::POST);
    assert_eq!(
        second.url(),
        "https://test-api.creem.io/v1/subscriptions/sub%2F123/cancel"
    );
    assert_common(second);
    assert_eq!(second.data(), json!({ "mode": "immediate" }));

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn recent_invoices_gets_the_transactions_page_and_maps_each_invoice(app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "*/v1/transactions/search*",
        client::response().status(200).json(json!({
            "items": [
                {
                    "id": "t2",
                    "description": "Pro yearly",
                    "amount": 12000,
                    "currency": "USD",
                    "status": "paid",
                    "created_at": 1767225600,
                },
                {
                    "id": "t1",
                    "description": "Pro monthly",
                    "amount": 1000,
                    "currency": "USD",
                    "status": "paid",
                    "created_at": 1767139200,
                },
            ],
            "pagination": {
                "total_records": 2,
                "total_pages": 1,
                "current_page": 1,
                "next_page": null,
                "prev_page": null,
            },
        })),
    );
    let billing = app.resolve::<dyn BillingProvider>().await;

    let invoices = billing.recent_invoices("cust_123", 3).await?;
    let expected = vec![
        Invoice {
            id: "t2".to_owned(),
            description: "Pro yearly".to_owned(),
            amount: 12000,
            currency: "USD".to_owned(),
            status: "paid".to_owned(),
            created_at: Timestamp::from_second(1_767_225_600).expect("a valid timestamp"),
        },
        Invoice {
            id: "t1".to_owned(),
            description: "Pro monthly".to_owned(),
            amount: 1000,
            currency: "USD".to_owned(),
            status: "paid".to_owned(),
            created_at: Timestamp::from_second(1_767_139_200).expect("a valid timestamp"),
        },
    ];
    assert_eq!(invoices, expected);
    assert!(!serde_json::to_string(&invoices)?.contains(KEY));

    let sent = http.sent();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request.method(), &Method::GET);
    let (base, query) = request.url().split_once('?').expect("a query string");
    assert_eq!(base, "https://test-api.creem.io/v1/transactions/search");
    let pairs: std::collections::HashMap<&str, &str> = query
        .split('&')
        .map(|pair| pair.split_once('=').expect("key=value"))
        .collect();
    assert_eq!(pairs.get("customer_id"), Some(&"cust_123"));
    assert_eq!(pairs.get("page_number"), Some(&"1"));
    assert_eq!(pairs.get("page_size"), Some(&"3"));
    assert_common(request);
    assert!(request.body().is_empty(), "the GET request has no body");

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn update_customer_email_patches_the_customer(app: Application) -> laravel::Result<()> {
    let http = client::fake().with(
        "test-api.creem.io/v1/customers",
        client::response()
            .status(200)
            .json(json!({ "id": "cust_123", "email": "new@example.com" })),
    );
    let billing = app.resolve::<dyn BillingProvider>().await;

    billing.update_customer_email("cust_123", "new@example.com").await?;

    let sent = http.sent();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request.method(), &Method::PATCH);
    assert_eq!(request.url(), "https://test-api.creem.io/v1/customers");
    assert_common(request);
    assert_eq!(
        request.data(),
        json!({ "customer_id": "cust_123", "email": "new@example.com" })
    );

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_non_success_status_is_ebilling_for_every_operation(app: Application) -> laravel::Result<()> {
    for status in [500u16, 401, 404, 422] {
        let http = client::fake().with("*", status);
        assert_all_operations_unavailable(&app).await;
        http.assert_sent_count(5);
        drop(http);
    }

    let http = client::fake().with(
        "*",
        client::response()
            .status(500)
            .body("Creem error creem-secret-body owner@example.com"),
    );
    app.get("/api/test/billing/portal")
        .await
        .assert_status(502)
        .assert_json(json!({ "success": false, "message": "E_BILLING", "status": 502 }));
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_transport_failure_or_bad_response_is_ebilling(app: Application) -> laravel::Result<()> {
    let billing = app.resolve::<dyn BillingProvider>().await;

    {
        let http = client::fake().with("*", client::failed_connection());
        assert_all_operations_unavailable(&app).await;
        http.assert_sent_count(5);
    }
    {
        let http = client::fake().with(
            "*/v1/customers/billing",
            client::response().status(200).body("not json"),
        );
        assert_billing_error(billing.customer_portal("cust_123").await);
        http.assert_sent_count(1);
    }
    {
        let http = client::fake().with(
            "*/v1/customers/billing",
            client::response()
                .status(200)
                .json(json!({ "expires_at": "2027-01-01T00:00:00Z" })),
        );
        assert_billing_error(billing.customer_portal("cust_123").await);
        http.assert_sent_count(1);
    }
    {
        let http = client::fake().with(
            "*/v1/checkouts",
            client::response()
                .status(200)
                .json(json!({ "checkout_url": "https://creem.io/checkout/abc" })),
        );
        assert_billing_error(billing.create_checkout(checkout_request()).await);
        http.assert_sent_count(1);
    }
    {
        let http = client::fake().with(
            "*/v1/checkouts",
            client::response().status(200).json(json!({ "id": "ch_123" })),
        );
        assert_billing_error(billing.create_checkout(checkout_request()).await);
        http.assert_sent_count(1);
    }
    {
        let http = client::fake().with(
            "*/v1/transactions/search*",
            client::response().status(200).json(json!({ "pagination": {} })),
        );
        assert_billing_error(billing.recent_invoices("cust_123", 3).await);
        http.assert_sent_count(1);
    }
    {
        let http = client::fake().with(
            "*/v1/transactions/search*",
            client::response().status(200).json(json!({
                "items": [{
                    "id": "t1",
                    "amount": 1000,
                    "currency": "USD",
                    "status": "paid",
                    "created_at": 1767139200,
                }]
            })),
        );
        assert_billing_error(billing.recent_invoices("cust_123", 3).await);
        http.assert_sent_count(1);
    }
    {
        let http = client::fake().with(
            "*/v1/transactions/search*",
            client::response().status(200).json(json!({
                "items": [{
                    "id": "t1",
                    "description": "Pro monthly",
                    "amount": 1000,
                    "currency": "USD",
                    "status": "paid",
                    "created_at": i64::MAX,
                }]
            })),
        );
        assert_billing_error(billing.recent_invoices("cust_123", 3).await);
        http.assert_sent_count(1);
    }

    Ok(())
}

#[laravel::test(app = billing_empty_key_app)]
async fn an_empty_key_makes_every_operation_unavailable_without_a_request(app: Application) -> laravel::Result<()> {
    let http = client::fake();

    assert_all_operations_unavailable(&app).await;

    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = billing_unset_app)]
async fn an_unset_key_makes_every_operation_unavailable_without_a_request(app: Application) -> laravel::Result<()> {
    let http = client::fake();

    assert_all_operations_unavailable(&app).await;

    http.assert_nothing_sent();
    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_default_fake_answers_every_operation_and_records_them(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let fake = Arc::new(FakeBilling::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>);

    app.get("/api/test/billing/portal")
        .await
        .assert_ok()
        .assert_json(json!({ "url": "https://creem.test/portal" }));

    let billing = app.resolve::<dyn BillingProvider>().await;
    let request = checkout_request();
    assert_eq!(
        billing.create_checkout(request.clone()).await?,
        Checkout {
            id: "ch_fake".to_owned(),
            url: "https://creem.test/checkout".to_owned(),
        }
    );
    assert_eq!(
        billing.customer_portal("cust_direct").await?,
        "https://creem.test/portal"
    );
    billing.cancel_subscription("sub_direct").await?;
    assert!(billing.recent_invoices("cust_direct", 5).await?.is_empty());
    billing
        .update_customer_email("cust_direct", "direct@example.com")
        .await?;

    assert_eq!(fake.checkout_requests(), vec![request]);
    assert_eq!(fake.portal_requests(), vec!["cust_123", "cust_direct"]);
    assert_eq!(fake.cancellations(), vec!["sub_direct"]);
    assert_eq!(fake.invoice_requests(), vec![("cust_direct".to_owned(), 5)]);
    assert_eq!(
        fake.email_updates(),
        vec![("cust_direct".to_owned(), "direct@example.com".to_owned())]
    );
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_fake_builders_set_results_and_record_each_call_in_order(_app: Application) -> laravel::Result<()> {
    let invoice = Invoice {
        id: "t1".to_owned(),
        description: "Pro monthly".to_owned(),
        amount: 1000,
        currency: "USD".to_owned(),
        status: "paid".to_owned(),
        created_at: Timestamp::from_second(1_767_139_200).expect("a valid timestamp"),
    };
    let fake = FakeBilling::new()
        .checkout("ch_2", "https://creem.test/checkout/2")
        .portal("https://creem.test/portal/2")
        .invoices(vec![invoice.clone()]);

    let first_request = checkout_request();
    let second_request = CheckoutRequest {
        product_id: "prod_pro_yearly".to_owned(),
        success_url: "https://app.test/teams/8/billing/return".to_owned(),
        customer_email: "second@example.com".to_owned(),
        team_id: 8,
    };
    let checkout = Checkout {
        id: "ch_2".to_owned(),
        url: "https://creem.test/checkout/2".to_owned(),
    };

    for request in [&first_request, &second_request] {
        assert_eq!(fake.create_checkout(request.clone()).await?, checkout);
    }
    assert_eq!(fake.customer_portal("cust_a").await?, "https://creem.test/portal/2");
    assert_eq!(fake.customer_portal("cust_b").await?, "https://creem.test/portal/2");
    fake.cancel_subscription("sub_a").await?;
    fake.cancel_subscription("sub_b").await?;
    assert_eq!(fake.recent_invoices("cust_a", 2).await?, vec![invoice.clone()]);
    assert_eq!(fake.recent_invoices("cust_b", 5).await?, vec![invoice]);
    fake.update_customer_email("cust_a", "a@example.com").await?;
    fake.update_customer_email("cust_b", "b@example.com").await?;

    assert_eq!(fake.checkout_requests(), vec![first_request, second_request]);
    assert_eq!(fake.portal_requests(), vec!["cust_a", "cust_b"]);
    assert_eq!(fake.cancellations(), vec!["sub_a", "sub_b"]);
    assert_eq!(
        fake.invoice_requests(),
        vec![("cust_a".to_owned(), 2), ("cust_b".to_owned(), 5)]
    );
    assert_eq!(
        fake.email_updates(),
        vec![
            ("cust_a".to_owned(), "a@example.com".to_owned()),
            ("cust_b".to_owned(), "b@example.com".to_owned()),
        ]
    );

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_fake_can_fail_only_the_selected_operations(_app: Application) -> laravel::Result<()> {
    let fake = FakeBilling::new()
        .fail(BillingOperation::RecentInvoices)
        .fail(BillingOperation::CancelSubscription);

    assert_billing_error(fake.recent_invoices("cust_123", 3).await);
    assert_eq!(fake.invoice_requests(), vec![("cust_123".to_owned(), 3)]);
    assert_billing_error(fake.cancel_subscription("sub_123").await);
    assert_eq!(fake.cancellations(), vec!["sub_123"]);

    assert_eq!(
        fake.create_checkout(checkout_request()).await?,
        Checkout {
            id: "ch_fake".to_owned(),
            url: "https://creem.test/checkout".to_owned(),
        }
    );
    assert_eq!(fake.customer_portal("cust_123").await?, "https://creem.test/portal");
    fake.update_customer_email("cust_123", "new@example.com").await?;
    assert_eq!(fake.checkout_requests(), vec![checkout_request()]);
    assert_eq!(fake.portal_requests(), vec!["cust_123"]);
    assert_eq!(
        fake.email_updates(),
        vec![("cust_123".to_owned(), "new@example.com".to_owned())]
    );

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_failing_checkout_does_not_fail_the_portal_route(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let fake = Arc::new(FakeBilling::new().fail(BillingOperation::CreateCheckout));
    app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>);

    app.get("/api/test/billing/portal")
        .await
        .assert_ok()
        .assert_json(json!({ "url": "https://creem.test/portal" }));

    let billing = app.resolve::<dyn BillingProvider>().await;
    assert_billing_error(billing.create_checkout(checkout_request()).await);
    assert_eq!(fake.portal_requests(), vec!["cust_123"]);
    assert_eq!(fake.checkout_requests(), vec![checkout_request()]);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn swapping_the_fake_uses_it_without_changing_billing_enabled(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let fake = Arc::new(FakeBilling::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>);

    app.get("/api/test/billing/portal")
        .await
        .assert_ok()
        .assert_json(json!({ "url": "https://creem.test/portal" }));
    assert_eq!(fake.portal_requests(), vec!["cust_123"]);
    http.assert_nothing_sent();

    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("billing_enabled", true);
    assert!(app.config().section::<Creem>().is_configured());

    Ok(())
}

#[laravel::test(app = billing_unset_app)]
async fn a_fresh_app_starts_without_a_key_and_billing_is_off(app: Application) -> laravel::Result<()> {
    let http = client::fake();

    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("billing_enabled", false);
    assert!(!app.config().section::<Creem>().is_configured());
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_empty_key_app)]
async fn an_empty_key_keeps_billing_off(app: Application) -> laravel::Result<()> {
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("billing_enabled", false);
    assert!(!app.config().section::<Creem>().is_configured());

    Ok(())
}

#[laravel::test(app = billing_blank_key_app)]
async fn a_blank_key_keeps_billing_off(app: Application) -> laravel::Result<()> {
    let http = client::fake();

    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("billing_enabled", false);
    assert!(!app.config().section::<Creem>().is_configured());
    assert_all_operations_unavailable(&app).await;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_live_app)]
async fn a_key_turns_billing_on_and_reads_the_settings(app: Application) -> laravel::Result<()> {
    let settings = app.config().section::<Creem>();
    assert_eq!(settings.api_key.as_deref(), Some(KEY));
    assert_eq!(settings.webhook_secret.as_deref(), Some("whsec_test_secret"));
    assert!(!settings.test_mode);
    assert!(settings.is_configured());

    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("billing_enabled", true);

    let user = User::factory().create().await?;
    let user = User::find_or_fail(user.id).await?;
    let team_id = user
        .current_team_id
        .ok_or_else(|| laravel::Error::msg("the user has no current team"))?;

    app.get(format!("/teams/{team_id}/dashboard"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("billing_enabled", true);

    Ok(())
}

#[laravel::test(app = billing_default_mode_app)]
async fn test_mode_is_true_when_the_setting_is_missing(app: Application) -> laravel::Result<()> {
    assert!(app.config().section::<Creem>().test_mode);
    assert!(app.config().section::<Creem>().is_configured());

    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("billing_enabled", true);

    Ok(())
}

#[laravel::test(app = billing_unset_app)]
async fn a_page_still_answers_when_billing_is_off_and_a_provider_call_fails(app: Application) -> laravel::Result<()> {
    let http = client::fake();

    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("billing_enabled", false);
    assert_all_operations_unavailable(&app).await;
    http.assert_nothing_sent();

    Ok(())
}

#[test]
fn the_example_env_files_document_the_creem_settings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (file, test_mode) in [
        (".env.example", "CREEM_TEST_MODE=true"),
        (".env.production.example", "CREEM_TEST_MODE=false"),
    ] {
        let contents = fs::read_to_string(root.join(file)).unwrap_or_else(|error| panic!("read {file}: {error}"));
        let lines: Vec<&str> = contents.lines().map(str::trim).collect();

        assert!(lines.contains(&"CREEM_API_KEY="), "{file} must contain CREEM_API_KEY=");
        assert!(
            lines.contains(&"CREEM_WEBHOOK_SECRET="),
            "{file} must contain CREEM_WEBHOOK_SECRET="
        );
        assert!(lines.contains(&test_mode), "{file} must contain {test_mode}");

        let comment = lines.iter().find(|line| {
            line.starts_with('#') && {
                let lower = line.to_lowercase();
                lower.contains("empty")
                    && lower.contains("creem_api_key")
                    && lower.contains("billing")
                    && lower.contains("off")
            }
        });
        assert!(
            comment.is_some(),
            "{file} must have a comment that an empty CREEM_API_KEY turns billing off"
        );
    }
}
