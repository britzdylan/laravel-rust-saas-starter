mod common;

use laravel::http::client;
use laravel_creem::{Creem, CreemError, Expandable, Mode, Product, ProductListRequest};
use serde_json::json;

#[laravel::test]
async fn customer_response_keeps_unknown_field_and_unknown_mode() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let _http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers?customer_id=cust_123",
                json!({
                    "id": "cust_123",
                    "mode": "preview",
                    "object": "customer",
                    "email": "user@example.com",
                    "future_field": "future_value"
                }),
            )
            .prevent_stray_requests();

        let result = client.customers().find("cust_123").await;

        let customer = result.expect("a customer with unknown values");
        assert_eq!(customer.mode, Mode::Unknown("preview".to_owned()));
        assert_eq!(customer.extra["future_field"], json!("future_value"));
    })
    .await;
}

#[laravel::test]
async fn product_response_keeps_unknown_field_and_unknown_mode() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let _http = client::fake()
            .with(
                "https://test-api.creem.io/v1/products?product_id=prod_123",
                json!({
                    "id": "prod_123",
                    "mode": "preview",
                    "object": "product",
                    "future_field": "future_value"
                }),
            )
            .prevent_stray_requests();

        let result = client.products().find("prod_123").await;

        let product = result.expect("a product with unknown values");
        assert_eq!(product.mode, Mode::Unknown("preview".to_owned()));
        assert_eq!(product.extra["future_field"], json!("future_value"));
    })
    .await;
}

#[laravel::test]
async fn page_total_and_extras_are_read() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let _http = client::fake()
            .with(
                "https://test-api.creem.io/v1/products/search*",
                json!({
                    "items": [],
                    "pagination": {
                        "total_records": 42,
                        "total_pages": 3,
                        "current_page": 1,
                        "next_page": 2,
                        "prev_page": null,
                        "future_pagination": "g"
                    },
                    "future_page": "p"
                }),
            )
            .prevent_stray_requests();

        let result = client.products().list(ProductListRequest::default()).await;

        let page = result.expect("a page with extras");
        assert_eq!(page.total(), 42);
        assert_eq!(page.pagination.total_records, 42);
        assert_eq!(page.pagination.next_page, Some(2));
        assert_eq!(page.pagination.prev_page, None);
        assert_eq!(page.extra["future_page"], json!("p"));
        assert_eq!(page.pagination.extra["future_pagination"], json!("g"));
    })
    .await;
}

#[laravel::test]
async fn expandable_product_reads_id_and_object() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();

    app.scope(async move || {
        let from_id =
            serde_json::from_value::<Expandable<Product>>(json!("prod_1")).expect("an id is a product reference");
        assert_eq!(from_id.id(), "prod_1");
        assert!(from_id.object().is_none());

        let from_object = serde_json::from_value::<Expandable<Product>>(json!({
            "id": "prod_1",
            "mode": "test",
            "object": "product",
            "name": "Desk lamp"
        }))
        .expect("an object is a product reference");
        assert_eq!(from_object.id(), "prod_1");
        let product = from_object.object().expect("the expanded product");
        assert_eq!(product.id, "prod_1");
        assert_eq!(product.name, Some("Desk lamp".to_owned()));
    })
    .await;
}

#[laravel::test]
async fn expandable_product_rejects_other_json_shapes() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();

    app.scope(async move || {
        let number = serde_json::from_value::<Expandable<Product>>(json!(123));
        assert!(number.is_err());

        let missing_id = serde_json::from_value::<Expandable<Product>>(json!({
            "mode": "test",
            "object": "product"
        }));
        assert!(missing_id.is_err());
    })
    .await;
}

#[laravel::test]
async fn a_non_string_mode_is_a_decode_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/products?product_id=prod_123",
                json!({
                    "id": "prod_123",
                    "mode": 123,
                    "object": "product"
                }),
            )
            .prevent_stray_requests();

        let result = client.products().find("prod_123").await;

        assert_eq!(result, Err(CreemError::Decode));
        http.assert_sent_count(1);
    })
    .await;
}
