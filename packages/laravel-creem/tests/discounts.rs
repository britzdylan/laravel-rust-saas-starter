mod common;

use std::collections::BTreeMap;

use laravel::http::Method;
use laravel::http::client;
use laravel_creem::{CreateFixedDiscountRequest, CreatePercentageDiscountRequest, Creem, CreemError, Mode};
use serde_json::{Value, json};

#[laravel::test]
async fn create_percentage_discount_sends_type_percentage_body() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/discounts",
                json!({
                    "id": "disc_123",
                    "mode": "test",
                    "object": "discount",
                    "status": "active",
                    "name": "Summer Sale",
                    "code": "SUMMER50",
                    "type": "percentage",
                    "amount": 50,
                    "percentage": 50,
                    "expiry_date": "2024-12-31T23:59:59Z",
                    "max_redemptions": 100,
                    "duration": "repeating",
                    "duration_in_months": 6,
                    "applies_to_products": ["prod_1"],
                    "redeem_count": 0,
                    "external_id": "summer-2024",
                    "write_result": {"result": "created", "dry_run": false, "changes": [], "warnings": []},
                    "future_field": "kept"
                }),
            )
            .prevent_stray_requests();

        let result = client
            .discounts()
            .create(CreatePercentageDiscountRequest {
                name: "Summer Sale".to_owned(),
                code: Some("SUMMER50".to_owned()),
                percentage: 50,
                expiry_date: Some("2024-12-31T23:59:59Z".to_owned()),
                max_redemptions: Some(100),
                duration: "repeating".to_owned(),
                duration_in_months: Some(6),
                applies_to_products: Some(vec!["prod_1".to_owned()]),
                external_id: Some("summer-2024".to_owned()),
                extra: BTreeMap::from([
                    ("applies_to_product_external_ids".to_owned(), json!(["pro-monthly"])),
                    ("type".to_owned(), json!("fixed")),
                    ("percentage".to_owned(), json!(99)),
                ]),
            })
            .await;

        let discount = result.expect("a created discount");
        assert_eq!(discount.id, "disc_123");
        assert_eq!(discount.mode, Mode::Test);
        assert_eq!(discount.object, "discount");
        assert_eq!(discount.status, Some("active".to_owned()));
        assert_eq!(discount.name, Some("Summer Sale".to_owned()));
        assert_eq!(discount.code, Some("SUMMER50".to_owned()));
        assert_eq!(discount.discount_type, Some("percentage".to_owned()));
        assert_eq!(discount.amount, Some(50));
        assert_eq!(discount.percentage, Some(50));
        assert_eq!(discount.expiry_date, Some("2024-12-31T23:59:59Z".to_owned()));
        assert_eq!(discount.max_redemptions, Some(100));
        assert_eq!(discount.duration, Some("repeating".to_owned()));
        assert_eq!(discount.duration_in_months, Some(6));
        assert_eq!(discount.applies_to_products, Some(vec!["prod_1".to_owned()]));
        assert_eq!(discount.redeem_count, Some(0));
        assert_eq!(discount.external_id, Some("summer-2024".to_owned()));
        assert_eq!(discount.extra["write_result"]["result"], json!("created"));
        assert_eq!(discount.extra["future_field"], json!("kept"));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/discounts"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data()
                    == json!({
                        "name": "Summer Sale",
                        "code": "SUMMER50",
                        "type": "percentage",
                        "percentage": 50,
                        "expiry_date": "2024-12-31T23:59:59Z",
                        "max_redemptions": 100,
                        "duration": "repeating",
                        "duration_in_months": 6,
                        "applies_to_products": ["prod_1"],
                        "external_id": "summer-2024",
                        "applies_to_product_external_ids": ["pro-monthly"]
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn create_fixed_discount_sends_type_fixed_amount_and_currency() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/discounts",
                json!({
                    "id": "disc_456",
                    "mode": "test",
                    "object": "discount",
                    "status": "active",
                    "name": "Welcome Bonus",
                    "code": "WELCOME20",
                    "type": "fixed",
                    "amount": 2000,
                    "currency": "USD",
                    "duration": "once",
                    "external_id": null
                }),
            )
            .prevent_stray_requests();

        let result = client
            .discounts()
            .create(CreateFixedDiscountRequest {
                name: "Welcome Bonus".to_owned(),
                code: Some("WELCOME20".to_owned()),
                amount: 2000,
                currency: "USD".to_owned(),
                duration: "once".to_owned(),
                extra: BTreeMap::from([
                    ("type".to_owned(), json!("percentage")),
                    ("amount".to_owned(), json!(1)),
                    ("currency".to_owned(), json!("EUR")),
                    ("note".to_owned(), json!("welcome")),
                ]),
                ..Default::default()
            })
            .await;

        let discount = result.expect("a created discount");
        assert_eq!(discount.id, "disc_456");
        assert_eq!(discount.discount_type, Some("fixed".to_owned()));
        assert_eq!(discount.amount, Some(2000));
        assert_eq!(discount.currency, Some("USD".to_owned()));
        assert_eq!(discount.external_id, None);

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/discounts"
                && request.header("content-type") == Some("application/json")
                && request.data()
                    == json!({
                        "name": "Welcome Bonus",
                        "code": "WELCOME20",
                        "type": "fixed",
                        "amount": 2000,
                        "currency": "USD",
                        "duration": "once",
                        "note": "welcome"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn find_discount_sends_get_with_discount_id_query() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/discounts?discount_id=disc_123",
                json!({
                    "id": "disc_123",
                    "mode": "test",
                    "object": "discount",
                    "status": "active",
                    "name": "Summer Sale",
                    "code": "SUMMER50",
                    "type": "percentage",
                    "percentage": 50,
                    "external_id": null
                }),
            )
            .prevent_stray_requests();

        let result = client.discounts().find("disc_123").await;

        let discount = result.expect("a found discount");
        assert_eq!(discount.id, "disc_123");
        assert_eq!(discount.code, Some("SUMMER50".to_owned()));
        assert_eq!(discount.percentage, Some(50));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/discounts?discount_id=disc_123"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn find_discount_by_code_sends_get_with_discount_code_query() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/discounts?discount_code=SUMMER50",
                json!({
                    "id": "disc_123",
                    "mode": "test",
                    "object": "discount",
                    "status": "active",
                    "name": "Summer Sale",
                    "code": "SUMMER50",
                    "type": "percentage",
                    "percentage": 50,
                    "external_id": null
                }),
            )
            .prevent_stray_requests();

        let result = client.discounts().find_by_code("SUMMER50").await;

        let discount = result.expect("a discount found by code");
        assert_eq!(discount.id, "disc_123");
        assert_eq!(discount.code, Some("SUMMER50".to_owned()));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/discounts?discount_code=SUMMER50"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn delete_discount_sends_delete_with_id_path() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/discounts/disc_123/delete",
                json!({
                    "id": "disc_123",
                    "mode": "test",
                    "object": "discount",
                    "status": "deleted",
                    "name": "Summer Sale",
                    "code": "SUMMER50",
                    "type": "percentage",
                    "external_id": null
                }),
            )
            .prevent_stray_requests();

        let result = client.discounts().delete("disc_123").await;

        let discount = result.expect("a deleted discount");
        assert_eq!(discount.id, "disc_123");
        assert_eq!(discount.status, Some("deleted".to_owned()));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::DELETE
                && request.url() == "https://test-api.creem.io/v1/discounts/disc_123/delete"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn create_discount_error_is_an_api_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Bad Request",
            "message": ["The code has already been taken."],
            "trace_id": "trace_400"
        });
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/discounts",
                client::response().status(400).json(body.clone()),
            )
            .prevent_stray_requests();

        let result = client
            .discounts()
            .create(CreateFixedDiscountRequest {
                name: "Welcome Bonus".to_owned(),
                code: Some("WELCOME20".to_owned()),
                amount: 2000,
                currency: "USD".to_owned(),
                duration: "once".to_owned(),
                ..Default::default()
            })
            .await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 400,
                error: "Bad Request".to_owned(),
                messages: vec!["The code has already been taken.".to_owned()],
                trace_id: Some("trace_400".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn a_discount_response_without_id_is_a_decode_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/discounts?discount_id=disc_123",
                json!({
                    "mode": "test",
                    "object": "discount",
                    "status": "active"
                }),
            )
            .prevent_stray_requests();

        let result = client.discounts().find("disc_123").await;

        assert_eq!(result, Err(CreemError::Decode));
        http.assert_sent_count(1);
    })
    .await;
}
