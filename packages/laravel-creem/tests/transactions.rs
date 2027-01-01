mod common;

use std::collections::BTreeMap;

use laravel::http::Method;
use laravel::http::client;
use laravel::time::Timestamp;
use laravel_creem::{Creem, CreemError, Mode, TransactionListRequest};
use serde_json::{Value, json};

fn empty_page() -> Value {
    json!({
        "items": [],
        "pagination": {
            "total_records": 0,
            "total_pages": 0,
            "current_page": 1,
            "next_page": null,
            "prev_page": null
        }
    })
}

fn full_transaction_json() -> Value {
    json!({
        "id": "txn_123",
        "mode": "test",
        "object": "transaction",
        "amount": 2000,
        "amount_paid": 2000,
        "discount_amount": 500,
        "currency": "USD",
        "type": "payment",
        "tax_country": "NL",
        "tax_amount": 210,
        "status": "paid",
        "refunded_amount": null,
        "order": "ord_123",
        "subscription": null,
        "customer": "cust_123",
        "description": "Subscription payment",
        "period_start": 1728734318000_i64,
        "period_end": 1731412718000_i64,
        "created_at": 1728734327109_i64,
        "future_field": "kept"
    })
}

#[laravel::test]
async fn find_transaction_sends_get_with_transaction_id_query() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/transactions?transaction_id=txn_123",
                full_transaction_json(),
            )
            .prevent_stray_requests();

        let result = client.transactions().find("txn_123").await;

        let transaction = result.expect("a found transaction");
        assert_eq!(transaction.id, "txn_123");
        assert_eq!(transaction.mode, Mode::Test);
        assert_eq!(transaction.object, "transaction");
        assert_eq!(transaction.amount, 2000);
        assert_eq!(transaction.amount_paid, Some(2000));
        assert_eq!(transaction.discount_amount, Some(500));
        assert_eq!(transaction.currency, "USD");
        assert_eq!(transaction.transaction_type, "payment");
        assert_eq!(transaction.tax_country, Some("NL".to_owned()));
        assert_eq!(transaction.tax_amount, Some(210));
        assert_eq!(transaction.status, "paid");
        assert_eq!(transaction.refunded_amount, None);
        assert_eq!(transaction.order, Some("ord_123".to_owned()));
        assert_eq!(transaction.subscription, None);
        assert_eq!(transaction.customer, Some("cust_123".to_owned()));
        assert_eq!(transaction.description, Some("Subscription payment".to_owned()));
        assert_eq!(
            transaction.period_start,
            Some(Timestamp::from_millisecond(1728734318000).expect("period start"))
        );
        assert_eq!(
            transaction.period_end,
            Some(Timestamp::from_millisecond(1731412718000).expect("period end"))
        );
        assert_eq!(
            transaction.created_at,
            Timestamp::from_millisecond(1728734327109).expect("created at")
        );
        assert_eq!(transaction.extra["future_field"], json!("kept"));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/transactions?transaction_id=txn_123"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn list_transactions_uses_default_pagination() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("https://test-api.creem.io/v1/transactions/search*", empty_page())
            .prevent_stray_requests();

        let result = client.transactions().list(TransactionListRequest::default()).await;

        let page = result.expect("a page of transactions");
        assert!(page.items.is_empty());
        assert_eq!(page.total(), 0);

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/transactions/search?page_number=1&page_size=20"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn list_transactions_sends_extra_filters_and_ignores_reserved_keys() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("https://test-api.creem.io/v1/transactions/search*", empty_page())
            .prevent_stray_requests();

        let result = client
            .transactions()
            .list(TransactionListRequest {
                page: 2,
                page_size: 15,
                extra: BTreeMap::from([
                    ("created_after".to_owned(), json!("2024-10-01")),
                    ("status".to_owned(), json!("paid")),
                    ("page_number".to_owned(), json!(9)),
                    ("page_size".to_owned(), json!(99)),
                    ("tag".to_owned(), json!("")),
                    ("note".to_owned(), Value::Null),
                    ("ids".to_owned(), json!(["a"])),
                ]),
            })
            .await;

        let page = result.expect("a page of transactions");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url()
                    == "https://test-api.creem.io/v1/transactions/search?created_after=2024-10-01&status=paid&page_number=2&page_size=15"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn transactions_by_customer_sends_customer_id_filter() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("https://test-api.creem.io/v1/transactions/search*", empty_page())
            .prevent_stray_requests();

        let result = client
            .transactions()
            .by_customer("cust_123", TransactionListRequest::default())
            .await;

        let page = result.expect("a page of transactions");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url()
                    == "https://test-api.creem.io/v1/transactions/search?customer_id=cust_123&page_number=1&page_size=20"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn transactions_by_order_sends_order_id_filter() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("https://test-api.creem.io/v1/transactions/search*", empty_page())
            .prevent_stray_requests();

        let result = client
            .transactions()
            .by_order("ord_456", TransactionListRequest::default())
            .await;

        let page = result.expect("a page of transactions");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url()
                    == "https://test-api.creem.io/v1/transactions/search?order_id=ord_456&page_number=1&page_size=20"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn transactions_by_product_sends_product_id_filter() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("https://test-api.creem.io/v1/transactions/search*", empty_page())
            .prevent_stray_requests();

        let result = client
            .transactions()
            .by_product("prod_789", TransactionListRequest::default())
            .await;

        let page = result.expect("a page of transactions");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url()
                    == "https://test-api.creem.io/v1/transactions/search?product_id=prod_789&page_number=1&page_size=20"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn transaction_without_description_is_read() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/transactions?transaction_id=txn_1",
                json!({
                    "id": "txn_1",
                    "mode": "test",
                    "object": "transaction",
                    "amount": 1000,
                    "currency": "USD",
                    "type": "invoice",
                    "status": "paid",
                    "created_at": 1728734327109_i64
                }),
            )
            .prevent_stray_requests();

        let result = client.transactions().find("txn_1").await;

        let transaction = result.expect("a transaction without a description");
        assert_eq!(transaction.description, None);
        assert_eq!(transaction.period_start, None);
        assert_eq!(transaction.period_end, None);
        assert_eq!(transaction.amount_paid, None);
        assert_eq!(
            transaction.created_at,
            Timestamp::from_millisecond(1728734327109).expect("created at")
        );

        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn transaction_created_at_is_a_timestamp_in_october_2024() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/transactions?transaction_id=txn_123",
                full_transaction_json(),
            )
            .prevent_stray_requests();

        let result = client.transactions().find("txn_123").await;

        let transaction = result.expect("a found transaction");
        assert_eq!(
            transaction.created_at,
            "2024-10-12T11:58:47.109Z".parse::<Timestamp>().expect("a timestamp")
        );
        assert_eq!(
            transaction.period_start,
            Some("2024-10-12T11:58:38.000Z".parse::<Timestamp>().expect("a timestamp"))
        );
        assert_eq!(
            transaction.period_end,
            Some("2024-11-12T11:58:38.000Z".parse::<Timestamp>().expect("a timestamp"))
        );
        assert_eq!(
            serde_json::to_value(&transaction).expect("a serialized transaction")["created_at"],
            json!(1728734327109_i64)
        );

        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn find_transaction_not_found_is_an_api_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Not Found",
            "message": ["Transaction not found"],
            "trace_id": "trace_404"
        });
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/transactions?transaction_id=missing",
                client::response().status(404).json(body.clone()),
            )
            .prevent_stray_requests();

        let result = client.transactions().find("missing").await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 404,
                error: "Not Found".to_owned(),
                messages: vec!["Transaction not found".to_owned()],
                trace_id: Some("trace_404".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn a_non_integer_transaction_time_is_a_decode_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/transactions?transaction_id=txn_1",
                json!({
                    "id": "txn_1",
                    "mode": "test",
                    "object": "transaction",
                    "amount": 1000,
                    "currency": "USD",
                    "type": "invoice",
                    "status": "paid",
                    "created_at": "2024-10-12T11:58:47.109Z"
                }),
            )
            .prevent_stray_requests();

        let result = client.transactions().find("txn_1").await;

        assert_eq!(result, Err(CreemError::Decode));
        http.assert_sent_count(1);
    })
    .await;

    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/transactions?transaction_id=txn_1",
                json!({
                    "id": "txn_1",
                    "mode": "test",
                    "object": "transaction",
                    "amount": 1000,
                    "currency": "USD",
                    "type": "invoice",
                    "status": "paid"
                }),
            )
            .prevent_stray_requests();

        let result = client.transactions().find("txn_1").await;

        assert_eq!(result, Err(CreemError::Decode));
        http.assert_sent_count(1);
    })
    .await;

    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/transactions?transaction_id=txn_1",
                json!({
                    "id": "txn_1",
                    "mode": "test",
                    "object": "transaction",
                    "amount": 1000,
                    "currency": "USD",
                    "type": "invoice",
                    "status": "paid",
                    "created_at": null
                }),
            )
            .prevent_stray_requests();

        let result = client.transactions().find("txn_1").await;

        assert_eq!(result, Err(CreemError::Decode));
        http.assert_sent_count(1);
    })
    .await;
}
