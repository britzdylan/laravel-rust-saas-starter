mod common;

use std::io::Write;
use std::sync::{Arc, LazyLock, Mutex};

use laravel::Application;
use laravel::http::Request;
use laravel::routing::Router;
use laravel::testing::{MakesHttpRequests, TestResponse};
use laravel_creem::{CreemConfig, CreemProfile, sign_creem_webhook, verify_creem_webhook};
use serde_json::Value;

async fn echo_body(request: Request) -> String {
    request
        .content()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default()
}

fn webhook_app(default_secret: Option<&str>, product_a_secret: Option<&str>) -> Application {
    let default_secret = default_secret.map(str::to_owned);
    let product_a_secret = product_a_secret.map(str::to_owned);

    common::configure()
        .with_config(move |config, _| {
            let creem = config.section_mut::<CreemConfig>();
            if let Some(profile) = creem.profiles.get_mut("default") {
                profile.webhook_secret = default_secret;
            }
            if let Some(secret) = product_a_secret {
                creem.profiles.insert(
                    "product_a".to_owned(),
                    CreemProfile {
                        api_key: None,
                        test_mode: true,
                        webhook_secret: Some(secret),
                    },
                );
            }
        })
        .with_routing(|routing, _| {
            routing.routes(|route: &mut Router| {
                route
                    .post("/creem-webhook/default", echo_body)
                    .middleware(verify_creem_webhook("default"));
                route
                    .post("/creem-webhook/product-a", echo_body)
                    .middleware(verify_creem_webhook("product_a"));
                route
                    .post("/creem-webhook/missing", echo_body)
                    .middleware(verify_creem_webhook("missing"));
            });
        })
        .create()
}

fn assert_handler_did_not_run(response: &TestResponse, body: &[u8]) {
    assert_ne!(response.status().as_u16(), 200, "the handler ran: {}", response.text());
    let text = response.text();
    let body = String::from_utf8_lossy(body);
    assert!(
        !text.contains(body.as_ref()),
        "the response contains the handler's echo of the body: {text}"
    );
}

fn assert_reported_error(logs: &LogLines, profile: &str) {
    let expected = format!("Creem webhook secret is required but not configured for profile '{profile}'.");
    let errors = logs.reported_errors();
    assert_eq!(errors.len(), 1, "expected one reported error: {:#?}", logs.json());
    assert_eq!(errors[0]["target"], "laravel::errors");
    assert_eq!(errors[0]["level"], "ERROR");
    assert_eq!(errors[0]["fields"]["message"].as_str(), Some(expected.as_str()));
}

fn assert_logs_do_not_contain(logs: &LogLines, forbidden: &[&str]) {
    let raw = logs.raw();
    for needle in forbidden {
        assert!(!raw.contains(needle), "logs leak `{needle}`:\n{raw}");
    }
}

#[derive(Clone, Default)]
struct LogLines(Arc<Mutex<Vec<u8>>>);

impl LogLines {
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        static REGISTERED: LazyLock<tracing::Dispatch> = LazyLock::new(|| {
            let dispatch = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
            drop(tracing::dispatcher::set_default(&dispatch));
            dispatch
        });
        LazyLock::force(&REGISTERED);

        let lines = Self::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .json()
            .with_current_span(true)
            .with_writer(lines.clone())
            .finish();

        (lines, tracing::subscriber::set_default(subscriber))
    }

    fn raw(&self) -> String {
        let bytes = self.0.lock().unwrap();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn json(&self) -> Vec<Value> {
        self.raw()
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn error_lines(&self) -> Vec<Value> {
        self.json()
            .into_iter()
            .filter(|line| line["level"] == "ERROR")
            .collect()
    }

    fn reported_errors(&self) -> Vec<Value> {
        self.error_lines()
            .into_iter()
            .filter(|line| line["target"] == "laravel::errors")
            .collect()
    }
}

impl Write for LogLines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogLines {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[laravel::test]
async fn a_valid_signature_reaches_the_handler_and_the_handler_reads_the_body_again() {
    let app = webhook_app(Some("secret_default"), None);
    let body: &[u8] = b"{\"id\":\"evt_1\",\"eventType\":\"checkout.completed\"}";
    let signature = sign_creem_webhook("secret_default", body);

    let (logs, _guard) = LogLines::capture();
    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .header("creem-signature", signature)
        .body(body.to_vec())
        .await;

    response.assert_status(200);
    assert_eq!(response.text(), std::str::from_utf8(body).unwrap());
    assert!(
        logs.error_lines().is_empty(),
        "unexpected error log: {:#?}",
        logs.json()
    );
}

#[laravel::test]
async fn a_signature_over_the_exact_body_with_spaces_is_accepted() {
    let app = webhook_app(Some("secret_default"), None);
    let spaced = b"{\"id\": \"evt_1\", \"eventType\": \"checkout.completed\"}";
    let compact = b"{\"id\":\"evt_1\",\"eventType\":\"checkout.completed\"}";

    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .header("creem-signature", sign_creem_webhook("secret_default", spaced))
        .body(spaced.to_vec())
        .await;
    response.assert_status(200);
    assert_eq!(response.text(), std::str::from_utf8(spaced).unwrap());

    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .header("creem-signature", sign_creem_webhook("secret_default", compact))
        .body(spaced.to_vec())
        .await;
    response.assert_status(403);
    assert_handler_did_not_run(&response, spaced);
}

#[laravel::test]
async fn a_missing_signature_returns_401_and_the_handler_does_not_run() {
    let app = webhook_app(Some("secret_default"), None);
    let body = br#"{"id":"evt_1","eventType":"checkout.completed"}"#;

    let (logs, _guard) = LogLines::capture();
    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .body(body.to_vec())
        .await;

    response.assert_status(401);
    assert_handler_did_not_run(&response, body);
    assert!(
        logs.error_lines().is_empty(),
        "unexpected error log: {:#?}",
        logs.json()
    );
}

#[laravel::test]
async fn a_wrong_signature_returns_403_and_the_handler_does_not_run() {
    let app = webhook_app(Some("secret_default"), None);
    let body = br#"{"id":"evt_1","eventType":"checkout.completed"}"#;

    let wrong_secret = sign_creem_webhook("different_secret", body);
    assert_eq!(wrong_secret.len(), 64);
    assert!(wrong_secret.chars().all(|ch| matches!(ch, '0'..='9' | 'a'..='f')));

    let valid = sign_creem_webhook("secret_default", body);
    let mut chars: Vec<char> = valid.chars().collect();
    chars[0] = if chars[0] == 'a' { 'b' } else { 'a' };
    let changed: String = chars.into_iter().collect();
    assert_ne!(changed, valid);

    let (logs, _guard) = LogLines::capture();
    for signature in [wrong_secret, changed] {
        let response = app
            .post("/creem-webhook/default")
            .header("content-type", "application/json")
            .header("creem-signature", signature)
            .body(body.to_vec())
            .await;
        response.assert_status(403);
        assert_handler_did_not_run(&response, body);
    }
    assert!(
        logs.error_lines().is_empty(),
        "unexpected error log: {:#?}",
        logs.json()
    );
}

#[laravel::test]
async fn a_non_hex_or_uppercase_signature_returns_403() {
    let app = webhook_app(Some("secret_default"), None);
    let body = br#"{"id":"evt_1","eventType":"checkout.completed"}"#;
    let cases = [
        ("not-hex".to_owned(), 403u16),
        ("z".repeat(64), 403),
        ("a".repeat(63), 403),
        ("A".repeat(64), 403),
        (String::new(), 401),
    ];

    let (logs, _guard) = LogLines::capture();
    for (signature, expected) in cases {
        let response = app
            .post("/creem-webhook/default")
            .header("content-type", "application/json")
            .header("creem-signature", signature)
            .body(body.to_vec())
            .await;
        response.assert_status(expected);
        assert_handler_did_not_run(&response, body);
    }
    assert!(
        logs.error_lines().is_empty(),
        "unexpected error log: {:#?}",
        logs.json()
    );
}

#[laravel::test]
async fn a_one_byte_or_one_space_body_change_returns_403() {
    let app = webhook_app(Some("secret_default"), None);
    let original = br#"{"id":"evt_1","eventType":"checkout.completed"}"#;
    let signature = sign_creem_webhook("secret_default", original);

    let with_space = br#"{"id":"evt_1", "eventType":"checkout.completed"}"#;
    let changed_byte = br#"{"id":"evt_2","eventType":"checkout.completed"}"#;

    for body in [with_space.as_slice(), changed_byte.as_slice()] {
        let response = app
            .post("/creem-webhook/default")
            .header("content-type", "application/json")
            .header("creem-signature", signature.clone())
            .body(body.to_vec())
            .await;
        response.assert_status(403);
        assert_handler_did_not_run(&response, body);
    }
}

#[laravel::test]
async fn a_non_json_body_with_a_signature_header_returns_400() {
    let app = webhook_app(Some("secret_default"), None);
    let body = b"not json";

    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .header("creem-signature", sign_creem_webhook("secret_default", body))
        .body(body.to_vec())
        .await;

    response.assert_status(400);
    assert_handler_did_not_run(&response, body);
}

#[laravel::test]
async fn a_profile_without_a_webhook_secret_returns_500_and_logs_the_profile_name() {
    let app = webhook_app(None, None);
    let body = br#"{"id":"evt_body_sentinel"}"#;

    let (logs, _guard) = LogLines::capture();
    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .header("creem-signature", "0".repeat(64))
        .body(body.to_vec())
        .await;

    response.assert_status(500);
    assert_handler_did_not_run(&response, body);
    assert_reported_error(&logs, "default");
    assert_logs_do_not_contain(&logs, &["evt_body_sentinel"]);
}

#[laravel::test]
async fn a_whitespace_only_or_empty_webhook_secret_returns_500() {
    let body = br#"{"id":"evt_1"}"#;

    for secret in ["   ", ""] {
        let app = webhook_app(Some(secret), None);
        let (logs, _guard) = LogLines::capture();
        let response = app
            .post("/creem-webhook/default")
            .header("content-type", "application/json")
            .header("creem-signature", "0".repeat(64))
            .body(body.to_vec())
            .await;
        response.assert_status(500);
        assert_handler_did_not_run(&response, body);
        assert_reported_error(&logs, "default");
    }

    let app = webhook_app(None, Some("   "));
    let (logs, _guard) = LogLines::capture();
    let response = app
        .post("/creem-webhook/product-a")
        .header("content-type", "application/json")
        .header("creem-signature", "0".repeat(64))
        .body(body.to_vec())
        .await;
    response.assert_status(500);
    assert_handler_did_not_run(&response, body);
    assert_reported_error(&logs, "product_a");
}

#[laravel::test]
async fn an_unknown_profile_returns_500_with_its_name() {
    let app = webhook_app(None, None);
    let body = br#"{"id":"evt_1"}"#;

    let (logs, _guard) = LogLines::capture();
    let response = app
        .post("/creem-webhook/missing")
        .header("content-type", "application/json")
        .header("creem-signature", "0".repeat(64))
        .body(body.to_vec())
        .await;

    response.assert_status(500);
    assert_handler_did_not_run(&response, body);
    assert_reported_error(&logs, "missing");
}

#[laravel::test]
async fn logs_never_contain_the_secret_or_the_body() {
    let app = webhook_app(Some("secret_default_sentinel_xyz"), Some("secret_product_sentinel_xyz"));
    let body = br#"{"id":"body_sentinel_xyz"}"#;

    let (logs, _guard) = LogLines::capture();

    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .header(
            "creem-signature",
            sign_creem_webhook("secret_default_sentinel_xyz", body),
        )
        .body(body.to_vec())
        .await;
    response.assert_status(200);
    assert_eq!(response.text(), std::str::from_utf8(body).unwrap());

    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .header("creem-signature", sign_creem_webhook("wrong_secret", body))
        .body(body.to_vec())
        .await;
    response.assert_status(403);

    let response = app
        .post("/creem-webhook/missing")
        .header("content-type", "application/json")
        .header("creem-signature", "0".repeat(64))
        .body(body.to_vec())
        .await;
    response.assert_status(500);

    assert_logs_do_not_contain(
        &logs,
        &[
            "secret_default_sentinel_xyz",
            "secret_product_sentinel_xyz",
            "body_sentinel_xyz",
        ],
    );
}

#[laravel::test]
async fn the_secret_check_comes_before_the_signature_header_check() {
    let app = webhook_app(None, None);
    let body = br#"{"id":"evt_1"}"#;

    let (logs, _guard) = LogLines::capture();
    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .body(body.to_vec())
        .await;

    response.assert_status(500);
    assert_handler_did_not_run(&response, body);
    assert_reported_error(&logs, "default");
}

#[laravel::test]
async fn a_product_a_route_accepts_only_the_product_a_secret() {
    let app = webhook_app(Some("secret_default"), Some("secret_product_a"));
    let body = br#"{"id":"evt_1","eventType":"checkout.completed"}"#;

    let response = app
        .post("/creem-webhook/product-a")
        .header("content-type", "application/json")
        .header("creem-signature", sign_creem_webhook("secret_product_a", body))
        .body(body.to_vec())
        .await;
    response.assert_status(200);
    assert_eq!(response.text(), std::str::from_utf8(body).unwrap());

    let response = app
        .post("/creem-webhook/product-a")
        .header("content-type", "application/json")
        .header("creem-signature", sign_creem_webhook("secret_default", body))
        .body(body.to_vec())
        .await;
    response.assert_status(403);
    assert_handler_did_not_run(&response, body);

    let response = app
        .post("/creem-webhook/default")
        .header("content-type", "application/json")
        .header("creem-signature", sign_creem_webhook("secret_product_a", body))
        .body(body.to_vec())
        .await;
    response.assert_status(403);
    assert_handler_did_not_run(&response, body);
}

#[test]
fn the_signing_function_matches_the_known_hmac_sha256_vector() {
    let signature = sign_creem_webhook("Jefe", b"what do ya want for nothing?");
    assert_eq!(
        signature,
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert_eq!(signature.len(), 64);
    assert!(
        signature.chars().all(|ch| matches!(ch, '0'..='9' | 'a'..='f')),
        "unexpected signature characters: {signature}"
    );

    let first = sign_creem_webhook("secret", b"{}");
    assert_eq!(first, sign_creem_webhook("secret", b"{}"));
    assert_ne!(first, sign_creem_webhook("secret", b"{} "));
    assert_ne!(first, sign_creem_webhook("other", b"{}"));
}
