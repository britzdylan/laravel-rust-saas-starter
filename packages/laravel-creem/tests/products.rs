mod common;

use std::collections::BTreeMap;

use laravel::http::Method;
use laravel::http::client;
use laravel_creem::{CreateProductRequest, Creem, CreemError, Mode, ProductListRequest};
use serde_json::{Value, json};

#[laravel::test]
async fn create_product_sends_post_body_and_extra() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/products",
                json!({
                    "id": "prod_new",
                    "mode": "test",
                    "object": "product",
                    "name": "Desk lamp",
                    "price": 1999,
                    "currency": "USD",
                    "billing_type": "onetime",
                    "future_response": "kept"
                }),
            )
            .prevent_stray_requests();

        let result = client
            .products()
            .create(CreateProductRequest {
                name: "Desk lamp".to_owned(),
                description: "A lamp".to_owned(),
                price: 1999,
                currency: "USD".to_owned(),
                billing_type: "onetime".to_owned(),
                extra: BTreeMap::from([("future_create".to_owned(), json!("sent"))]),
                ..Default::default()
            })
            .await;

        let product = result.expect("a created product");
        assert_eq!(product.id, "prod_new");
        assert_eq!(product.mode, Mode::Test);
        assert_eq!(product.name, Some("Desk lamp".to_owned()));
        assert_eq!(product.price, Some(1999));
        assert_eq!(product.extra["future_response"], json!("kept"));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/products"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data()
                    == json!({
                        "name": "Desk lamp",
                        "description": "A lamp",
                        "price": 1999,
                        "currency": "USD",
                        "billing_type": "onetime",
                        "future_create": "sent"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn find_product_sends_get_with_product_id_query() {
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
                    "mode": "test",
                    "object": "product",
                    "name": "Desk lamp"
                }),
            )
            .prevent_stray_requests();

        let result = client.products().find("prod_123").await;

        let product = result.expect("a found product");
        assert_eq!(product.id, "prod_123");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/products?product_id=prod_123"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn list_products_uses_default_pagination() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/products/search*",
                json!({
                    "items": [{"id": "prod_1", "mode": "test", "object": "product"}],
                    "pagination": {
                        "total_records": 1,
                        "total_pages": 1,
                        "current_page": 1,
                        "next_page": null,
                        "prev_page": null
                    }
                }),
            )
            .prevent_stray_requests();

        let result = client.products().list(ProductListRequest::default()).await;

        let page = result.expect("a page of products");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.total(), 1);

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/products/search?page_number=1&page_size=20"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn list_products_sends_filters_and_extra_filters() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/products/search*",
                json!({
                    "items": [],
                    "pagination": {
                        "total_records": 0,
                        "total_pages": 0,
                        "current_page": 1,
                        "next_page": null,
                        "prev_page": null
                    }
                }),
            )
            .prevent_stray_requests();

        let result = client
            .products()
            .list(ProductListRequest {
                page: 2,
                page_size: 15,
                status: Some("active".to_owned()),
                external_id: Some("pro-monthly".to_owned()),
                extra: BTreeMap::from([("billing_type".to_owned(), json!("recurring"))]),
            })
            .await;

        let page = result.expect("a page of products");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url()
                    == "https://test-api.creem.io/v1/products/search?status=active&external_id=pro-monthly&billing_type=recurring&page_number=2&page_size=15"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn list_products_omits_empty_filters() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/products/search*",
                json!({
                    "items": [],
                    "pagination": {
                        "total_records": 0,
                        "total_pages": 0,
                        "current_page": 1,
                        "next_page": null,
                        "prev_page": null
                    }
                }),
            )
            .prevent_stray_requests();

        let result = client
            .products()
            .list(ProductListRequest {
                status: Some(String::new()),
                external_id: Some("   ".to_owned()),
                extra: BTreeMap::from([
                    ("billing_type".to_owned(), json!("")),
                    ("tag".to_owned(), Value::Null),
                    ("blank".to_owned(), json!("  ")),
                ]),
                ..Default::default()
            })
            .await;

        let page = result.expect("a page of products");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.url() == "https://test-api.creem.io/v1/products/search?page_number=1&page_size=20"
        });
    })
    .await;
}

#[laravel::test]
async fn list_products_ignores_reserved_filter_keys() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/products/search*",
                json!({
                    "items": [],
                    "pagination": {
                        "total_records": 0,
                        "total_pages": 0,
                        "current_page": 1,
                        "next_page": null,
                        "prev_page": null
                    }
                }),
            )
            .prevent_stray_requests();

        let result = client
            .products()
            .list(ProductListRequest {
                page: 2,
                page_size: 15,
                extra: BTreeMap::from([
                    ("page_number".to_owned(), json!(9)),
                    ("page_size".to_owned(), json!(99)),
                ]),
                ..Default::default()
            })
            .await;

        let page = result.expect("a page of products");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.url() == "https://test-api.creem.io/v1/products/search?page_number=2&page_size=15"
        });
    })
    .await;
}

#[laravel::test]
async fn create_product_propagates_api_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Bad Request",
            "message": ["Name is required"],
            "trace_id": "trace_400"
        });
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/products",
                client::response().status(400).json(body.clone()),
            )
            .prevent_stray_requests();

        let result = client
            .products()
            .create(CreateProductRequest {
                name: "Desk lamp".to_owned(),
                description: "A lamp".to_owned(),
                price: 1999,
                currency: "USD".to_owned(),
                billing_type: "onetime".to_owned(),
                ..Default::default()
            })
            .await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 400,
                error: "Bad Request".to_owned(),
                messages: vec!["Name is required".to_owned()],
                trace_id: Some("trace_400".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/products"
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.header("content-type") == Some("application/json")
                && request.data()
                    == json!({
                        "name": "Desk lamp",
                        "description": "A lamp",
                        "price": 1999,
                        "currency": "USD",
                        "billing_type": "onetime"
                    })
        });
    })
    .await;
}
