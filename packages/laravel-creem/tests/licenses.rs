mod common;

use std::collections::BTreeMap;

use laravel::http::Method;
use laravel::http::client;
use laravel_creem::{Creem, CreemError, LicenseInstance, LicenseStatus, Mode};
use serde_json::json;

#[laravel::test]
async fn validate_license_with_instance_sends_key_and_instance_id() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/licenses/validate",
                json!({
                    "id": "lic_123",
                    "mode": "test",
                    "object": "license",
                    "product_id": "prod_abc123",
                    "status": "active",
                    "key": "ABC123-XYZ456-XYZ456-XYZ456",
                    "activation": 1,
                    "activation_limit": 5,
                    "expires_at": "2025-12-31T23:59:59Z",
                    "created_at": "2024-01-01T00:00:00Z",
                    "instance": {
                        "id": "inst_123",
                        "mode": "test",
                        "object": "license-instance",
                        "name": "John's MacBook Pro",
                        "status": "active",
                        "created_at": "2024-01-01T00:00:00Z"
                    },
                    "future_field": "kept"
                }),
            )
            .prevent_stray_requests();

        let result = client
            .licenses()
            .validate("ABC123-XYZ456-XYZ456-XYZ456", Some("inst_123"))
            .await;

        let license = result.expect("a validated license");
        assert_eq!(license.id, "lic_123");
        assert_eq!(license.mode, Mode::Test);
        assert_eq!(license.object, "license");
        assert_eq!(license.status, LicenseStatus::Active);
        assert_eq!(license.product_id, Some("prod_abc123".to_owned()));
        assert_eq!(license.key, Some("ABC123-XYZ456-XYZ456-XYZ456".to_owned()));
        assert_eq!(license.activation, Some(1));
        assert_eq!(license.activation_limit, Some(5));
        assert_eq!(license.expires_at, Some("2025-12-31T23:59:59Z".to_owned()));
        assert_eq!(license.created_at, Some("2024-01-01T00:00:00Z".to_owned()));
        assert_eq!(
            license.instance,
            Some(LicenseInstance {
                id: "inst_123".to_owned(),
                mode: Mode::Test,
                object: "license-instance".to_owned(),
                name: Some("John's MacBook Pro".to_owned()),
                status: Some("active".to_owned()),
                created_at: Some("2024-01-01T00:00:00Z".to_owned()),
                extra: BTreeMap::new(),
            })
        );
        assert_eq!(license.extra["future_field"], json!("kept"));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/licenses/validate"
                && request.header("content-type") == Some("application/json")
                && request.header("accept") == Some("application/json")
                && request.header("x-api-key") == Some("creem_key_123")
                && request.data()
                    == json!({
                        "key": "ABC123-XYZ456-XYZ456-XYZ456",
                        "instance_id": "inst_123"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn validate_license_without_instance_sends_only_key() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/licenses/validate",
                json!({
                    "id": "lic_123",
                    "mode": "test",
                    "object": "license",
                    "status": "inactive"
                }),
            )
            .prevent_stray_requests();

        let result = client.licenses().validate("ABC123-XYZ456-XYZ456-XYZ456", None).await;

        let license = result.expect("a validated license");
        assert_eq!(license.status, LicenseStatus::Inactive);
        assert_eq!(license.instance, None);

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/licenses/validate"
                && request.header("content-type") == Some("application/json")
                && request.data() == json!({"key": "ABC123-XYZ456-XYZ456-XYZ456"})
        });
    })
    .await;
}

#[laravel::test]
async fn activate_license_sends_key_and_instance_name() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/licenses/activate",
                json!({
                    "id": "lic_123",
                    "mode": "test",
                    "object": "license",
                    "status": "active",
                    "key": "ABC123-XYZ456-XYZ456-XYZ456",
                    "activation": 1,
                    "instance": {
                        "id": "inst_new",
                        "mode": "test",
                        "object": "license-instance",
                        "name": "johns-macbook-pro",
                        "status": "active"
                    }
                }),
            )
            .prevent_stray_requests();

        let result = client
            .licenses()
            .activate("ABC123-XYZ456-XYZ456-XYZ456", "johns-macbook-pro")
            .await;

        let license = result.expect("an activated license");
        assert_eq!(license.status, LicenseStatus::Active);
        assert_eq!(license.activation, Some(1));
        let instance = license.instance.expect("a license instance");
        assert_eq!(instance.id, "inst_new");
        assert_eq!(instance.name, Some("johns-macbook-pro".to_owned()));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/licenses/activate"
                && request.header("content-type") == Some("application/json")
                && request.data()
                    == json!({
                        "key": "ABC123-XYZ456-XYZ456-XYZ456",
                        "instance_name": "johns-macbook-pro"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn deactivate_license_sends_key_and_instance_id() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/licenses/deactivate",
                json!({
                    "id": "lic_123",
                    "mode": "test",
                    "object": "license",
                    "status": "active",
                    "key": "ABC123-XYZ456-XYZ456-XYZ456",
                    "activation": 0
                }),
            )
            .prevent_stray_requests();

        let result = client
            .licenses()
            .deactivate("ABC123-XYZ456-XYZ456-XYZ456", "inst_123")
            .await;

        let license = result.expect("a deactivated license");
        assert_eq!(license.id, "lic_123");
        assert_eq!(license.activation, Some(0));

        http.assert_sent_count(1);
        http.assert_sent(|request| {
            request.method() == Method::POST
                && request.url() == "https://test-api.creem.io/v1/licenses/deactivate"
                && request.header("content-type") == Some("application/json")
                && request.data()
                    == json!({
                        "key": "ABC123-XYZ456-XYZ456-XYZ456",
                        "instance_id": "inst_123"
                    })
        });
    })
    .await;
}

#[laravel::test]
async fn expired_license_is_a_normal_result() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/licenses/validate",
                client::response().status(200).json(json!({
                    "id": "lic_123",
                    "mode": "test",
                    "object": "license",
                    "status": "expired"
                })),
            )
            .prevent_stray_requests();

        let result = client.licenses().validate("EXPIRED-KEY", Some("inst_123")).await;

        let license = result.expect("an expired license is a normal result");
        assert_eq!(license.status, LicenseStatus::Expired);
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn disabled_license_is_a_normal_result() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/licenses/validate",
                client::response().status(200).json(json!({
                    "id": "lic_123",
                    "mode": "test",
                    "object": "license",
                    "status": "disabled"
                })),
            )
            .prevent_stray_requests();

        let result = client.licenses().validate("DISABLED-KEY", None).await;

        let license = result.expect("a disabled license is a normal result");
        assert_eq!(license.status, LicenseStatus::Disabled);
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn license_status_keeps_unknown_text() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/licenses/validate",
                client::response().status(200).json(json!({
                    "id": "lic_123",
                    "mode": "test",
                    "object": "license",
                    "status": "revoked"
                })),
            )
            .prevent_stray_requests();

        let result = client.licenses().validate("KEY", None).await;

        let license = result.expect("a license with an unknown status");
        assert_eq!(license.status, LicenseStatus::Unknown("revoked".to_owned()));
        assert_eq!(
            serde_json::to_value(&license.status).expect("a serialized license status"),
            json!("revoked")
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn license_status_reads_every_known_value() {
    let cases = [
        ("inactive", LicenseStatus::Inactive),
        ("active", LicenseStatus::Active),
        ("expired", LicenseStatus::Expired),
        ("disabled", LicenseStatus::Disabled),
    ];

    for (text, expected) in cases {
        let status = serde_json::from_value::<LicenseStatus>(json!(text)).expect("a known license status");
        assert_eq!(status, expected);
        assert_eq!(
            serde_json::to_value(&status).expect("a serialized license status"),
            json!(text)
        );
    }
}

#[laravel::test]
async fn validate_license_not_found_is_an_api_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let body = json!({
            "error": "Not Found",
            "message": ["License key not found"],
            "trace_id": "trace_404"
        });
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/licenses/validate",
                client::response().status(404).json(body.clone()),
            )
            .prevent_stray_requests();

        let result = client.licenses().validate("UNKNOWN-KEY", None).await;

        assert_eq!(
            result,
            Err(CreemError::Api {
                status: 404,
                error: "Not Found".to_owned(),
                messages: vec!["License key not found".to_owned()],
                trace_id: Some("trace_404".to_owned()),
                body: Some(body),
            })
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn a_non_string_license_status_is_a_decode_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/licenses/validate",
                json!({
                    "id": "lic_123",
                    "mode": "test",
                    "object": "license",
                    "status": 123
                }),
            )
            .prevent_stray_requests();

        let result = client.licenses().validate("KEY", None).await;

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
                "https://test-api.creem.io/v1/licenses/validate",
                json!({
                    "id": "lic_123",
                    "mode": "test",
                    "object": "license"
                }),
            )
            .prevent_stray_requests();

        let result = client.licenses().validate("KEY", None).await;

        assert_eq!(result, Err(CreemError::Decode));
        http.assert_sent_count(1);
    })
    .await;
}
