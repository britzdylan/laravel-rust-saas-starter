mod common;

use std::collections::BTreeMap;

use laravel::http::Method;
use laravel::http::client;
use laravel_creem::{CheckoutCustomer, CreateCheckoutRequest, Creem, CreemError, Expandable};
use serde_json::{Value, json};

#[laravel::test]
async fn create_checkout_sends_post_body_and_returns_checkout() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/checkouts",
                json!({
                    "id": "chk_123",
                    "mode": "test",
                    "object": "checkout",
                    "status": "pending",
                    "checkout_url": "https://checkout.creem.io/chk_123",
                    "product": "prod_1",
                    "units": 2,
                    "request_id": "req_1",
                    "future_response": "kept"
                }),
            )
            .prevent_stray_requests();

        let result = client
            .checkouts()
            .create(CreateCheckoutRequest {
                product_id: Some("prod_1".to_owned()),
                units: Some(2),
                discount_code: Some("SUMMER2024".to_owned()),
                customer: Some(CheckoutCustomer {
                    id: Some("cust_1".to_owned()),
                    email: Some("user@example.com".to_owned()),
                    name: Some("John Doe".to_owned()),
                    ..Default::default()
                }),
                custom_fields: Some(vec![json!({
                    "type": "text",
                    "key": "company",
                    "label": "Company",
                    "optional": true
                })]),
                success_url: Some("https://example.com/return".to_owned()),
                request_id: Some("req_1".to_owned()),
                metadata: Some(BTreeMap::from([("plan".to_owned(), json!("pro"))])),
                extra: BTreeMap::from([("affiliate_code".to_owned(), json!("aff_abc123"))]),
            })
            .await;

        let checkout = result.expect("a created checkout");
        assert_eq!(checkout.id, "chk_123");
        assert_eq!(checkout.status, Some("pending".to_owned()));
        assert_eq!(
            checkout.checkout_url,
            Some("https://checkout.creem.io/chk_123".to_owned())
        );
        assert_eq!(checkout.product, Some(Expandable::Id("prod_1".to_owned())));
        assert_eq!(checkout.extra["future_response"], json!("kept"));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/checkouts"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data()
                    == json!({
                        "product_id": "prod_1",
                        "units": 2,
                        "discount_code": "SUMMER2024",
                        "customer": {
                            "id": "cust_1",
                            "email": "user@example.com",
                            "name": "John Doe"
                        },
                        "custom_fields": [{
                            "type": "text",
                            "key": "company",
                            "label": "Company",
                            "optional": true
                        }],
                        "success_url": "https://example.com/return",
                        "request_id": "req_1",
                        "metadata": {"plan": "pro"},
                        "affiliate_code": "aff_abc123"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn find_checkout_sends_get_with_checkout_id_query() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/checkouts?checkout_id=chk_123",
                json!({
                    "id": "chk_123",
                    "mode": "test",
                    "object": "checkout",
                    "checkout_url": "https://checkout.creem.io/chk_123"
                }),
            )
            .prevent_stray_requests();

        let result = client.checkouts().find("chk_123").await;

        let checkout = result.expect("a found checkout");
        assert_eq!(checkout.id, "chk_123");
        assert_eq!(
            checkout.checkout_url,
            Some("https://checkout.creem.io/chk_123".to_owned())
        );

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/checkouts?checkout_id=chk_123"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn create_checkout_allows_price_only_extra() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/checkouts",
                json!({
                    "id": "chk_123",
                    "mode": "test",
                    "object": "checkout"
                }),
            )
            .prevent_stray_requests();

        let result = client
            .checkouts()
            .create(CreateCheckoutRequest {
                extra: BTreeMap::from([
                    ("price_id".to_owned(), json!("pprice_1")),
                    ("payment_method_id".to_owned(), json!("pm_1")),
                    ("off_session".to_owned(), json!(true)),
                ]),
                ..Default::default()
            })
            .await;

        assert!(result.is_ok(), "expected Ok(Checkout), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/checkouts"
                && request.data()
                    == json!({
                        "price_id": "pprice_1",
                        "payment_method_id": "pm_1",
                        "off_session": true
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn create_checkout_rejects_product_and_price_ids() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake().prevent_stray_requests();

        let result = client
            .checkouts()
            .create(CreateCheckoutRequest {
                product_id: Some("prod_1".to_owned()),
                extra: BTreeMap::from([("price_id".to_owned(), json!("pprice_1"))]),
                ..Default::default()
            })
            .await;

        let error = result.expect_err("product id and price id is invalid");
        assert_eq!(error, CreemError::InvalidRequest);
        assert_eq!(error.to_string(), "Creem request is invalid.");
        let error: laravel::Error = error.into();
        assert_eq!(error.status().as_u16(), 500);
        http.assert_sent_count(0);
    })
    .await;
}

#[laravel::test]
async fn create_checkout_rejects_direct_charge_with_product_id() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake().prevent_stray_requests();

        let result = client
            .checkouts()
            .create(CreateCheckoutRequest {
                product_id: Some("prod_1".to_owned()),
                extra: BTreeMap::from([("payment_method_id".to_owned(), json!("pm_1"))]),
                ..Default::default()
            })
            .await;

        assert_eq!(result, Err(CreemError::InvalidRequest));
        http.assert_sent_count(0);
    })
    .await;
}

#[laravel::test]
async fn create_checkout_rejects_off_session_with_product_id() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake().prevent_stray_requests();

        let result = client
            .checkouts()
            .create(CreateCheckoutRequest {
                product_id: Some("prod_1".to_owned()),
                extra: BTreeMap::from([("off_session".to_owned(), json!(true))]),
                ..Default::default()
            })
            .await;

        assert_eq!(result, Err(CreemError::InvalidRequest));
        http.assert_sent_count(0);
    })
    .await;
}
