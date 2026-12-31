mod common;

use laravel::http::client;
use laravel_creem::{Creem, CreemError};
use serde_json::{Value, json};

#[laravel::test]
async fn api_error_keeps_status_error_messages_trace_id_and_body() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Bad Request",
            "message": ["Product not found"],
            "trace_id": "trace_123",
        });
        let http = client::fake()
            .with("test-api.creem.io/*", client::response().status(404).json(body.clone()))
            .prevent_stray_requests();

        let result = client.get::<Value>("products/{id}", &[("id", "prod_1")], &[]).await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 404,
                error: "Bad Request".to_owned(),
                messages: vec!["Product not found".to_owned()],
                trace_id: Some("trace_123".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn a_string_message_is_one_message() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Bad Request",
            "message": "Product not found",
            "trace_id": "trace_str",
        });
        let http = client::fake()
            .with("test-api.creem.io/*", client::response().status(400).json(body.clone()))
            .prevent_stray_requests();

        let result = client.get::<Value>("products", &[], &[]).await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 400,
                error: "Bad Request".to_owned(),
                messages: vec!["Product not found".to_owned()],
                trace_id: Some("trace_str".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn a_missing_message_uses_unknown_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "trace_id": "trace_403",
            "status": 403,
            "error": "Forbidden",
            "timestamp": 1706889600000_i64,
        });
        let http = client::fake()
            .with("test-api.creem.io/*", client::response().status(403).json(body.clone()))
            .prevent_stray_requests();

        let result = client.get::<Value>("products", &[], &[]).await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 403,
                error: "Forbidden".to_owned(),
                messages: vec!["Unknown error".to_owned()],
                trace_id: Some("trace_403".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn a_non_json_error_body_is_still_an_api_error() {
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
                    .push(client::response().status(400).body("not json"))
                    .push(
                        client::response()
                            .status(400)
                            .json(json!({"message": ["only message"]})),
                    )
                    .push(client::response().status(400).json(json!([1, 2]))),
            )
            .prevent_stray_requests();

        let non_json = client.get::<Value>("products", &[], &[]).await;
        assert_eq!(
            non_json,
            Err(CreemError::Api {
                status: 400,
                error: "Error".to_owned(),
                messages: vec!["Unknown error".to_owned()],
                trace_id: None,
                body: None,
            })
        );

        let without_error_or_trace = client.get::<Value>("products", &[], &[]).await;
        assert_eq!(
            without_error_or_trace,
            Err(CreemError::Api {
                status: 400,
                error: "Error".to_owned(),
                messages: vec!["only message".to_owned()],
                trace_id: None,
                body: Some(json!({"message": ["only message"]})),
            })
        );

        let non_object = client.get::<Value>("products", &[], &[]).await;
        assert_eq!(
            non_object,
            Err(CreemError::Api {
                status: 400,
                error: "Error".to_owned(),
                messages: vec!["Unknown error".to_owned()],
                trace_id: None,
                body: Some(json!([1, 2])),
            })
        );

        http.assert_sent_count(3);
    })
    .await;
}

#[laravel::test]
async fn errors_have_their_response_status() {
    fn status_of(error: CreemError) -> u16 {
        let error: laravel::Error = error.into();
        error.status().as_u16()
    }

    assert_eq!(status_of(CreemError::ProfileNotFound("missing".to_owned())), 500);
    assert_eq!(status_of(CreemError::MissingApiKey), 500);
    assert_eq!(
        status_of(CreemError::Api {
            status: 404,
            error: "Bad Request".to_owned(),
            messages: vec![],
            trace_id: None,
            body: None,
        }),
        502
    );
    assert_eq!(status_of(CreemError::Connection), 502);
    assert_eq!(status_of(CreemError::Decode), 502);
}

#[laravel::test]
async fn display_texts_are_exact() {
    let cases = [
        (
            CreemError::ProfileNotFound("missing".to_owned()),
            "Creem profile 'missing' not found in configuration.",
        ),
        (
            CreemError::MissingApiKey,
            "Creem API key is required but not configured.",
        ),
        (
            CreemError::Api {
                status: 404,
                error: "Bad Request".to_owned(),
                messages: vec![],
                trace_id: None,
                body: None,
            },
            "Creem API error with status 404.",
        ),
        (CreemError::Connection, "Creem API connection failed."),
        (CreemError::Decode, "Creem API response could not be decoded."),
    ];

    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected);
    }
}

#[laravel::test]
async fn error_display_and_debug_do_not_leak_the_key_or_response_body() {
    let sentinels = [
        "key_sentinel_xyz",
        "error_sentinel",
        "message_sentinel",
        "trace_sentinel",
        "body_sentinel",
    ];

    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "key_sentinel_xyz")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    let client_debug = format!("{:?}", client);
    assert!(client_debug.starts_with("CreemClient"), "{client_debug}");
    for sentinel in sentinels {
        assert!(!client_debug.contains(sentinel), "{client_debug} leaks {sentinel}");
    }

    app.scope(async move || {
        let body = json!({
            "error": "error_sentinel",
            "message": ["message_sentinel"],
            "trace_id": "trace_sentinel",
            "extra": "body_sentinel",
        });
        let http = client::fake()
            .with(
                "test-api.creem.io/*",
                client::sequence()
                    .push(client::response().status(404).json(body))
                    .push(client::response().status(404).body("body_sentinel")),
            )
            .prevent_stray_requests();

        let error = client
            .get::<Value>("products", &[], &[])
            .await
            .expect_err("a 404 is an error");
        let display = format!("{error}");
        let debug = format!("{error:?}");
        assert_eq!(display, "Creem API error with status 404.");
        assert_eq!(debug, "Api { status: 404 }");
        for sentinel in sentinels {
            assert!(!display.contains(sentinel), "{display} leaks {sentinel}");
            assert!(!debug.contains(sentinel), "{debug} leaks {sentinel}");
        }

        let config_errors = [
            CreemError::Connection,
            CreemError::Decode,
            CreemError::ProfileNotFound("message_sentinel".to_owned()),
            CreemError::MissingApiKey,
        ];
        for error in config_errors {
            for output in [format!("{error}"), format!("{error:?}")] {
                for sentinel in ["key_sentinel_xyz", "body_sentinel"] {
                    assert!(!output.contains(sentinel), "{output} leaks {sentinel}");
                }
            }
        }

        let non_json_error = client
            .get::<Value>("products", &[], &[])
            .await
            .expect_err("a 404 is an error");
        for output in [format!("{non_json_error}"), format!("{non_json_error:?}")] {
            assert!(!output.contains("body_sentinel"), "{output} leaks body_sentinel");
        }

        http.assert_sent_count(2);
    })
    .await;
}
