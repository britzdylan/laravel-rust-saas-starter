mod common;

use std::collections::BTreeMap;

use laravel::http::Method;
use laravel::http::client;
use laravel_creem::{
    CancelMode, Creem, CreemError, Expandable, SubscriptionListRequest, SubscriptionStatus, UpdateBehavior,
    UpdateSubscriptionItem, UpdateSubscriptionRequest,
};
use serde_json::{Value, json};

#[laravel::test]
async fn find_subscription_sends_get_with_subscription_id_query() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions?subscription_id=sub_123",
                json!({
                    "id": "sub_123",
                    "mode": "test",
                    "object": "subscription",
                    "status": "active",
                    "product": "prod_1",
                    "customer": "cust_1",
                    "future_field": "kept"
                }),
            )
            .prevent_stray_requests();

        let result = client.subscriptions().find("sub_123").await;

        let subscription = result.expect("a found subscription");
        assert_eq!(subscription.id, "sub_123");
        assert_eq!(subscription.status, SubscriptionStatus::Active);
        assert_eq!(subscription.product, Some(Expandable::Id("prod_1".to_owned())));
        assert_eq!(subscription.customer, Some(Expandable::Id("cust_1".to_owned())));
        assert_eq!(subscription.extra["future_field"], json!("kept"));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/subscriptions?subscription_id=sub_123"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn list_subscriptions_uses_default_pagination() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/search*",
                json!({
                    "items": [{"id": "sub_1", "mode": "test", "object": "subscription", "status": "active"}],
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

        let result = client.subscriptions().list(SubscriptionListRequest::default()).await;

        let page = result.expect("a page of subscriptions");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.total(), 1);

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url() == "https://test-api.creem.io/v1/subscriptions/search?page_number=1&page_size=20"
                && request.data() == Value::Null
        });
    })
    .await;
}

#[laravel::test]
async fn list_subscriptions_sends_filters_and_ignores_reserved_keys() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/search*",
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
            .subscriptions()
            .list(SubscriptionListRequest {
                page: 2,
                page_size: 15,
                extra: BTreeMap::from([
                    ("product_id".to_owned(), json!("prod_1")),
                    ("status".to_owned(), json!("active")),
                    ("page_number".to_owned(), json!(9)),
                    ("page_size".to_owned(), json!(99)),
                    ("tag".to_owned(), json!("")),
                    ("note".to_owned(), Value::Null),
                ]),
            })
            .await;

        let page = result.expect("a page of subscriptions");
        assert!(page.items.is_empty());

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET
                && request.url()
                    == "https://test-api.creem.io/v1/subscriptions/search?product_id=prod_1&status=active&page_number=2&page_size=15"
                && request.data() == Value::Null
        });
    })
    .await;
}

fn subscription_json() -> Value {
    json!({
        "id": "sub_123",
        "mode": "test",
        "object": "subscription",
        "status": "active"
    })
}

#[laravel::test]
async fn pause_subscription_sends_post_with_empty_body() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123/pause",
                subscription_json(),
            )
            .prevent_stray_requests();

        let result = client.subscriptions().pause("sub_123").await;

        assert!(result.is_ok(), "expected Ok(Subscription), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/subscriptions/sub_123/pause"
                && request.header("content-type") == Some("application/json")
                && request.data() == json!({})
        });
    })
    .await;
}

#[laravel::test]
async fn resume_subscription_sends_post_with_empty_body() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123/resume",
                subscription_json(),
            )
            .prevent_stray_requests();

        let result = client.subscriptions().resume("sub_123").await;

        assert!(result.is_ok(), "expected Ok(Subscription), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/subscriptions/sub_123/resume"
                && request.header("content-type") == Some("application/json")
                && request.data() == json!({})
        });
    })
    .await;
}

#[laravel::test]
async fn upgrade_subscription_defaults_to_proration_charge_immediately() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    assert_eq!(UpdateBehavior::default(), UpdateBehavior::ProrationChargeImmediately);

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123/upgrade",
                subscription_json(),
            )
            .prevent_stray_requests();

        let result = client
            .subscriptions()
            .upgrade("sub_123", "prod_2", UpdateBehavior::default())
            .await;

        assert!(result.is_ok(), "expected Ok(Subscription), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/subscriptions/sub_123/upgrade"
                && request.header("content-type") == Some("application/json")
                && request.data()
                    == json!({
                        "product_id": "prod_2",
                        "update_behavior": "proration-charge-immediately"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn upgrade_subscription_sends_each_update_behavior() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123/upgrade",
                client::sequence().push(subscription_json()).push(subscription_json()),
            )
            .prevent_stray_requests();

        let charge = client
            .subscriptions()
            .upgrade("sub_123", "prod_2", UpdateBehavior::ProrationCharge)
            .await;
        assert!(charge.is_ok(), "expected Ok(Subscription), got {charge:?}");

        let none = client
            .subscriptions()
            .upgrade("sub_123", "prod_2", UpdateBehavior::ProrationNone)
            .await;
        assert!(none.is_ok(), "expected Ok(Subscription), got {none:?}");

        http.assert_sent_count(2);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/subscriptions/sub_123/upgrade"
                && request.data()
                    == json!({
                        "product_id": "prod_2",
                        "update_behavior": "proration-charge"
                    })
        });
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/subscriptions/sub_123/upgrade"
                && request.data()
                    == json!({
                        "product_id": "prod_2",
                        "update_behavior": "proration-none"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn update_subscription_sends_items_behavior_and_extra() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123",
                subscription_json(),
            )
            .prevent_stray_requests();

        let result = client
            .subscriptions()
            .update(
                "sub_123",
                UpdateSubscriptionRequest {
                    items: Some(vec![UpdateSubscriptionItem {
                        id: "sub_item_1".to_owned(),
                        product_id: Some("prod_2".to_owned()),
                        product_external_id: None,
                        price_id: Some("pprice_2".to_owned()),
                        units: Some(3),
                        extra: BTreeMap::new(),
                    }]),
                    update_behavior: Some(UpdateBehavior::ProrationNone),
                    extra: BTreeMap::from([("metadata".to_owned(), json!({"plan": "pro"}))]),
                },
            )
            .await;

        assert!(result.is_ok(), "expected Ok(Subscription), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/subscriptions/sub_123"
                && request.header("content-type") == Some("application/json")
                && request.data()
                    == json!({
                        "items": [{
                            "id": "sub_item_1",
                            "product_id": "prod_2",
                            "price_id": "pprice_2",
                            "units": 3
                        }],
                        "update_behavior": "proration-none",
                        "metadata": {"plan": "pro"}
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn update_subscription_with_empty_request_sends_empty_object() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123",
                subscription_json(),
            )
            .prevent_stray_requests();

        let result = client
            .subscriptions()
            .update("sub_123", UpdateSubscriptionRequest::default())
            .await;

        assert!(result.is_ok(), "expected Ok(Subscription), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/subscriptions/sub_123"
                && request.data() == json!({})
        });
    })
    .await;
}

#[laravel::test]
async fn upgrade_subscription_payment_declined_is_an_api_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Payment Required",
            "message": ["subscription_change_payment_declined"],
            "trace_id": "trace_402"
        });
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123/upgrade",
                client::response().status(402).json(body.clone()),
            )
            .prevent_stray_requests();

        let result = client
            .subscriptions()
            .upgrade("sub_123", "prod_2", UpdateBehavior::ProrationChargeImmediately)
            .await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 402,
                error: "Payment Required".to_owned(),
                messages: vec!["subscription_change_payment_declined".to_owned()],
                trace_id: Some("trace_402".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn cancel_subscription_defaults_to_scheduled() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    assert_eq!(CancelMode::default(), CancelMode::Scheduled);

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123/cancel",
                subscription_json(),
            )
            .prevent_stray_requests();

        let result = client.subscriptions().cancel("sub_123", CancelMode::default()).await;

        assert!(result.is_ok(), "expected Ok(Subscription), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/subscriptions/sub_123/cancel"
                && request.header("content-type") == Some("application/json")
                && request.data() == json!({"mode": "scheduled", "onExecute": "cancel"})
        });
    })
    .await;
}

#[laravel::test]
async fn cancel_subscription_immediate_omits_on_execute() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123/cancel",
                subscription_json(),
            )
            .prevent_stray_requests();

        let result = client.subscriptions().cancel("sub_123", CancelMode::Immediate).await;

        assert!(result.is_ok(), "expected Ok(Subscription), got {result:?}");

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/subscriptions/sub_123/cancel"
                && request.data() == json!({"mode": "immediate"})
        });
    })
    .await;
}

#[laravel::test]
async fn cancel_subscription_error_is_an_api_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Bad Request",
            "message": ["Invalid cancel mode"],
            "trace_id": "trace_400"
        });
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions/sub_123/cancel",
                client::response().status(400).json(body.clone()),
            )
            .prevent_stray_requests();

        let result = client.subscriptions().cancel("sub_123", CancelMode::Scheduled).await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 400,
                error: "Bad Request".to_owned(),
                messages: vec!["Invalid cancel mode".to_owned()],
                trace_id: Some("trace_400".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
    })
    .await;
}
