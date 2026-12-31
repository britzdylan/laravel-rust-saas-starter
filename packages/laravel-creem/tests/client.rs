mod common;

use laravel::http::Method;
use laravel::http::client::{self, Request};
use laravel::time::ToSpan;
use laravel_creem::{Creem, CreemConfig, CreemError};
use serde_json::{Value, json};

fn key_appears_only_in_the_api_key_header(request: &Request, key: &str) -> bool {
    !request.url().contains(key)
        && !String::from_utf8_lossy(request.body()).contains(key)
        && request
            .headers()
            .iter()
            .all(|(name, value)| name.as_str() == "x-api-key" || !value.to_str().is_ok_and(|text| text.contains(key)))
}

#[laravel::test]
async fn test_mode_request_sends_base_url_headers_and_body() {
    let app = common::configure()
        .with_envs([
            ("CREEM_API_KEY", "creem_key_123"),
            ("CREEM_TEST_MODE", "true"),
            ("CREEM_TEST_API_URL", "https://test-api.example.test/v1"),
            ("CREEM_API_URL", "https://api.example.test/v1"),
        ])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("https://test-api.example.test/v1/products", json!({"id": "prod_1"}))
            .prevent_stray_requests();

        let result = client
            .post::<Value>("products", &[], json!({"name": "Desk lamp", "price": 1999}))
            .await;

        assert_eq!(result, Ok(json!({"id": "prod_1"})));
        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.example.test/v1/products"
                && request.header("x-api-key") == Some("creem_key_123")
                && request.header("accept") == Some("application/json")
                && request.header("content-type") == Some("application/json")
                && request.data() == json!({"name": "Desk lamp", "price": 1999})
                && request.header("authorization").is_none()
                && request.header("proxy-authorization").is_none()
                && request.header("cookie").is_none()
                && key_appears_only_in_the_api_key_header(request, "creem_key_123")
        });
    })
    .await;
}

#[laravel::test]
async fn live_mode_request_sends_base_url_headers_and_body() {
    let app = common::configure()
        .with_envs([
            ("CREEM_API_KEY", "live_key_456"),
            ("CREEM_TEST_MODE", "false"),
            ("CREEM_TEST_API_URL", "https://test-api.example.test/v1"),
            ("CREEM_API_URL", "https://api.example.test/v1"),
        ])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("https://api.example.test/v1/products", json!({"id": "prod_2"}))
            .prevent_stray_requests();

        let result = client.post::<Value>("products", &[], json!({"name": "Desk"})).await;

        assert_eq!(result, Ok(json!({"id": "prod_2"})));
        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://api.example.test/v1/products"
                && request.header("x-api-key") == Some("live_key_456")
                && request.header("accept") == Some("application/json")
                && request.header("content-type") == Some("application/json")
                && request.data() == json!({"name": "Desk"})
                && request.header("authorization").is_none()
                && request.header("proxy-authorization").is_none()
                && request.header("cookie").is_none()
                && key_appears_only_in_the_api_key_header(request, "live_key_456")
        });
        http.assert_not_sent(|request| request.url().contains("test-api.example.test"));
    })
    .await;
}

#[laravel::test]
async fn an_id_with_a_slash_stays_in_one_path_segment() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("https://test-api.creem.io/v1/products/*", json!({}))
            .prevent_stray_requests();

        let result = client
            .get::<Value>("products/{id}", &[("id", "../products")], &[])
            .await;

        assert_eq!(result, Ok(json!({})));
        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::GET && request.url() == "https://test-api.creem.io/v1/products/..%2Fproducts"
        });
    })
    .await;
}

#[laravel::test]
async fn a_get_sends_query_parameters() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("https://test-api.creem.io/v1/products/search*", json!({"items": []}))
            .prevent_stray_requests();

        let result = client
            .get::<Value>("products/search", &[], &[("page_size", "10"), ("page_number", "1")])
            .await;

        assert_eq!(result, Ok(json!({"items": []})));
        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.url() == "https://test-api.creem.io/v1/products/search?page_size=10&page_number=1"
        });
    })
    .await;
}

#[laravel::test]
async fn a_200_with_an_unreadable_body_is_a_decode_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("test-api.creem.io/*", client::response().status(200).body("not json"))
            .prevent_stray_requests();

        let result = client.get::<Value>("products", &[], &[]).await;

        match result {
            Err(error) => {
                assert_eq!(error, CreemError::Decode);
                assert_eq!(error.to_string(), "Creem API response could not be decoded.");
            }
            Ok(value) => panic!("expected a decode error, got {value}"),
        }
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
                "test-api.creem.io/*",
                client::response().status(200).json(json!({"id": "prod_1"})),
            )
            .prevent_stray_requests();

        let result = client.get::<String>("products", &[], &[]).await;

        assert_eq!(result, Err(CreemError::Decode));
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn client_requires_an_api_key() {
    let app = common::configure().with_envs([("CREEM_API_KEY", "")]).create();
    let creem = app.resolve::<Creem>().await;

    assert!(!creem.is_configured());

    let config_before = app.config().section::<CreemConfig>().clone();
    let creem_before = format!("{:?}", *creem);

    let error = creem.client().expect_err("no key means no client");

    assert_eq!(error, CreemError::MissingApiKey);
    assert_eq!(error.to_string(), "Creem API key is required but not configured.");

    let config = app.config().section::<CreemConfig>();
    assert_eq!(config.profiles, config_before.profiles);
    assert_eq!(config.api_url, config_before.api_url);
    assert_eq!(config.test_api_url, config_before.test_api_url);
    assert_eq!(config.webhook_path, config_before.webhook_path);
    assert_eq!(config.timeout, config_before.timeout);
    assert_eq!(config.retry_times, config_before.retry_times);
    assert_eq!(config.retry_sleep, config_before.retry_sleep);

    let creem_after = app.resolve::<Creem>().await;
    assert_eq!(format!("{:?}", *creem_after), creem_before);
    assert!(!creem_after.is_configured());
}

#[laravel::test]
async fn a_get_retries_503_until_it_succeeds() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "test-api.creem.io/*",
                client::sequence().push(503).push(503).push(json!({"ok": true})),
            )
            .prevent_stray_requests();

        let result = client.get::<Value>("products", &[], &[]).await;

        assert_eq!(result, Ok(json!({"ok": true})));
        http.assert_sent_count(3);
    })
    .await;
}

#[laravel::test]
async fn a_get_retries_a_connection_error_and_a_429() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "test-api.creem.io/*",
                client::sequence()
                    .push(client::failed_connection())
                    .push(json!({"ok": true})),
            )
            .prevent_stray_requests();

        let result = client.get::<Value>("products", &[], &[]).await;

        assert_eq!(result, Ok(json!({"ok": true})));
        http.assert_sent_count(2);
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
                "test-api.creem.io/*",
                client::sequence().push(429).push(json!({"ok": true})),
            )
            .prevent_stray_requests();

        let result = client.get::<Value>("products", &[], &[]).await;

        assert_eq!(result, Ok(json!({"ok": true})));
        http.assert_sent_count(2);
    })
    .await;
}

#[laravel::test]
async fn timeout_and_total_timeout_use_the_config_timeout() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .with_config(|config, _| {
            config.section_mut::<CreemConfig>().timeout = 10.milliseconds().into();
        })
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "test-api.creem.io/*",
                client::sequence().push(503).push(json!({"ok": true})),
            )
            .prevent_stray_requests();

        let result = client.get::<Value>("products", &[], &[]).await;

        match result {
            Err(CreemError::Api { status, .. }) => assert_eq!(status, 503),
            other => panic!("expected an API error with status 503, got {other:?}"),
        }
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn a_get_that_keeps_failing_returns_an_api_error_after_three_requests() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("test-api.creem.io/*", client::response().status(503))
            .prevent_stray_requests();

        let result = client.get::<Value>("products", &[], &[]).await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 503,
                error: "Error".to_owned(),
                messages: vec!["Unknown error".to_owned()],
                trace_id: None,
                body: None,
            })
        );
        http.assert_sent_count(3);
    })
    .await;
}

#[laravel::test]
async fn a_post_does_not_retry_a_503() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Service Unavailable",
            "message": ["try later"],
            "trace_id": "trace_503",
        });
        let http = client::fake()
            .with("test-api.creem.io/*", client::response().status(503).json(body.clone()))
            .prevent_stray_requests();

        let result = client.post::<Value>("products", &[], json!({"name": "Desk"})).await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 503,
                error: "Service Unavailable".to_owned(),
                messages: vec!["try later".to_owned()],
                trace_id: Some("trace_503".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn patch_and_delete_do_not_retry() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with("test-api.creem.io/*", client::response().status(503))
            .prevent_stray_requests();

        let patch = client
            .patch::<Value>("products/{id}", &[("id", "prod_1")], json!({"name": "Desk"}))
            .await;
        match patch {
            Err(CreemError::Api { status, .. }) => assert_eq!(status, 503),
            other => panic!("expected an API error with status 503, got {other:?}"),
        }
        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::PATCH && request.url() == "https://test-api.creem.io/v1/products/prod_1"
        });

        let delete = client.delete::<Value>("products/{id}", &[("id", "prod_1")]).await;
        match delete {
            Err(CreemError::Api { status, .. }) => assert_eq!(status, 503),
            other => panic!("expected an API error with status 503, got {other:?}"),
        }
        http.assert_sent_count(2);
        http.assert_sent(|request| {
            request.method() == Method::DELETE && request.url() == "https://test-api.creem.io/v1/products/prod_1"
        });
    })
    .await;
}
