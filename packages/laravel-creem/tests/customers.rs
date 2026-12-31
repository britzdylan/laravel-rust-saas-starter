mod common;

use std::collections::BTreeMap;

use laravel::http::Method;
use laravel::http::client;
use laravel_creem::{Creem, CreemError, CustomerListRequest, UpdateCustomerRequest};
use serde_json::{Value, json};

#[laravel::test]
async fn find_customer_sends_get_with_customer_id_query() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers?customer_id=cust_123",
                json!({
                    "id": "cust_123",
                    "mode": "test",
                    "object": "customer",
                    "email": "user@example.com",
                    "name": "John Doe"
                }),
            )
            .prevent_stray_requests();

        let result = client.customers().find("cust_123").await;

        let customer = result.expect("a found customer");
        assert_eq!(customer.id, "cust_123");
        assert_eq!(customer.email, "user@example.com");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/customers?customer_id=cust_123"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn find_customer_by_email_sends_get_with_email_query() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers?email=user%40example.com",
                json!({
                    "id": "cust_123",
                    "mode": "test",
                    "object": "customer",
                    "email": "user@example.com"
                }),
            )
            .prevent_stray_requests();

        let result = client.customers().find_by_email("user@example.com").await;

        let customer = result.expect("a found customer");
        assert_eq!(customer.id, "cust_123");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/customers?email=user%40example.com"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn list_customers_uses_default_pagination() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers/list*",
                json!({
                    "items": [{
                        "id": "cust_1",
                        "mode": "test",
                        "object": "customer",
                        "email": "user@example.com"
                    }],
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

        let result = client.customers().list(CustomerListRequest::default()).await;

        let page = result.expect("a page of customers");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.total(), 1);

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/customers/list?page_number=1&page_size=20"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn list_customers_sends_email_and_extra_filter() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers/list*",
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
            .customers()
            .list(CustomerListRequest {
                page: 3,
                page_size: 25,
                email: Some("user@example.com".to_owned()),
                extra: BTreeMap::from([("tag".to_owned(), json!("vip"))]),
            })
            .await;

        let page = result.expect("a page of customers");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url()
                    == "https://test-api.creem.io/v1/customers/list?email=user%40example.com&tag=vip&page_number=3&page_size=25"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn create_portal_link_returns_customer_portal_link() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers/billing",
                json!({
                    "customer_portal_link": "https://portal.creem.io/abc123",
                    "expires_at": "2026-01-01T00:00:00Z",
                    "future_response": "kept"
                }),
            )
            .prevent_stray_requests();

        let result = client.customers().create_portal_link("cust_123").await;

        assert_eq!(result, Ok("https://portal.creem.io/abc123".to_owned()));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/customers/billing"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data() == json!({"customer_id": "cust_123"})
        });
    })
    .await;
}

#[laravel::test]
async fn update_customer_sends_only_set_fields() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers",
                json!({
                    "id": "cust_123",
                    "mode": "test",
                    "object": "customer",
                    "email": "jane@example.com",
                    "name": "Jane Doe"
                }),
            )
            .prevent_stray_requests();

        let result = client
            .customers()
            .update(
                "cust_123",
                UpdateCustomerRequest {
                    name: Some("Jane Doe".to_owned()),
                    email: Some("jane@example.com".to_owned()),
                    ..Default::default()
                },
            )
            .await;

        assert!(result.is_ok(), "expected Ok(Customer), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::PATCH
                && request.url() == "https://test-api.creem.io/v1/customers"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data()
                    == json!({
                        "customer_id": "cust_123",
                        "name": "Jane Doe",
                        "email": "jane@example.com"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn update_customer_with_no_fields_sends_only_customer_id() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers",
                json!({
                    "id": "cust_123",
                    "mode": "test",
                    "object": "customer",
                    "email": "user@example.com"
                }),
            )
            .prevent_stray_requests();

        let result = client
            .customers()
            .update("cust_123", UpdateCustomerRequest::default())
            .await;

        assert!(result.is_ok(), "expected Ok(Customer), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::PATCH
                && request.url() == "https://test-api.creem.io/v1/customers"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data() == json!({"customer_id": "cust_123"})
        });
    })
    .await;
}

#[laravel::test]
async fn update_customer_sends_null_to_clear_metadata_and_external_id() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers",
                json!({
                    "id": "cust_123",
                    "mode": "test",
                    "object": "customer",
                    "email": "user@example.com"
                }),
            )
            .prevent_stray_requests();

        let result = client
            .customers()
            .update(
                "cust_123",
                UpdateCustomerRequest {
                    metadata: Some(None),
                    external_id: Some(None),
                    ..Default::default()
                },
            )
            .await;

        assert!(result.is_ok(), "expected Ok(Customer), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::PATCH
                && request.url() == "https://test-api.creem.io/v1/customers"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data()
                    == json!({
                        "customer_id": "cust_123",
                        "metadata": null,
                        "external_id": null
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn list_customers_omits_empty_filters_and_ignores_reserved_keys() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers/list*",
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
            .customers()
            .list(CustomerListRequest {
                page: 2,
                page_size: 15,
                email: Some(String::new()),
                extra: BTreeMap::from([
                    ("page_number".to_owned(), json!(9)),
                    ("page_size".to_owned(), json!(99)),
                    ("tag".to_owned(), json!("")),
                ]),
            })
            .await;

        let page = result.expect("a page of customers");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.url() == "https://test-api.creem.io/v1/customers/list?page_number=2&page_size=15"
        });
    })
    .await;
}

#[laravel::test]
async fn update_customer_conflict_is_an_api_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Conflict",
            "message": ["Email already in use"],
            "trace_id": "trace_409"
        });
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers",
                client::response().status(409).json(body.clone()),
            )
            .prevent_stray_requests();

        let result = client
            .customers()
            .update(
                "cust_123",
                UpdateCustomerRequest {
                    email: Some("taken@example.com".to_owned()),
                    ..Default::default()
                },
            )
            .await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 409,
                error: "Conflict".to_owned(),
                messages: vec!["Email already in use".to_owned()],
                trace_id: Some("trace_409".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::PATCH
                && request.url() == "https://test-api.creem.io/v1/customers"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data()
                    == json!({
                        "customer_id": "cust_123",
                        "email": "taken@example.com"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn create_portal_link_without_link_is_a_decode_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/customers/billing",
                json!({"expires_at": "2026-01-01T00:00:00Z"}),
            )
            .prevent_stray_requests();

        let result = client.customers().create_portal_link("cust_123").await;

        assert_eq!(result, Err(CreemError::Decode));
        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/customers/billing"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data() == json!({"customer_id": "cust_123"})
        });
    })
    .await;
}
