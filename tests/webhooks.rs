use std::fs;
use std::path::Path;

use app::events::teams::MemberRemoved;
use app::jobs::DeliverWebhook;
use app::mail::WebhookDisabled;
use app::models::{Team, User, WebhookEndpoint};
use hmac::{Hmac, KeyInit, Mac};
use laravel::db;
use laravel::http::Method;
use laravel::http::client;
use laravel::mail;
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::Sha256;

const PASSWORD: &str = "Secret123";
const SUBSCRIBED_URL: &str = "https://93.184.216.34/hook";

fn page_title(title: &str) -> String {
    format!("{title} · {}", laravel::config().app.name)
}

fn webhooks_path(team: &Team) -> String {
    format!("/teams/{}/webhooks", team.id)
}

fn edit_path(team: &Team, endpoint_id: u64) -> String {
    format!("/teams/{}/webhooks/{endpoint_id}/edit", team.id)
}

fn endpoint_path(team: &Team, endpoint_id: u64) -> String {
    format!("/teams/{}/webhooks/{endpoint_id}", team.id)
}

fn test_path(team: &Team, endpoint_id: u64) -> String {
    format!("/teams/{}/webhooks/{endpoint_id}/test", team.id)
}

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .email("ada@example.com")
                .locale("en")
                .password(PASSWORD)
        })
        .create()
        .await
}

async fn grace() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| {
            user.first_name("Grace")
                .last_name("Hopper")
                .email("grace@example.com")
                .locale("en")
                .password(PASSWORD)
        })
        .create()
        .await
}

async fn bea() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| {
            user.first_name("Bea")
                .last_name("Barker")
                .email("bea@example.com")
                .locale("de")
                .password(PASSWORD)
        })
        .create()
        .await
}

fn assert_only_page_props(page: &laravel::inertia::AssertablePage, expected: &[&str]) {
    let shared = &page.page().metadata.shared_props;
    let mut own: Vec<&str> = page
        .page()
        .props
        .keys()
        .map(String::as_str)
        .filter(|key| !shared.iter().any(|name| name.as_str() == *key))
        .collect();
    own.sort_unstable();

    let mut expected = expected.to_vec();
    expected.sort_unstable();

    assert_eq!(own, expected, "the page has its own props: {own:?}");
}

fn assert_not_found(response: &TestResponse) {
    response
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);
}

fn session_errors(response: &TestResponse) -> Value {
    response
        .session("errors")
        .unwrap_or_else(|| panic!("the response has no validation errors"))
        .get("default")
        .cloned()
        .unwrap_or_else(|| panic!("the response has no default validation form"))
}

#[derive(Debug, Clone, db::FromRow)]
struct EndpointRow {
    id: u64,
    team_id: u64,
    url: String,
    events: String,
    secret: String,
    enabled: bool,
    failure_count: i64,
}

impl EndpointRow {
    fn event_list(&self) -> Vec<String> {
        serde_json::from_str(&self.events).expect("events is a JSON string array")
    }
}

async fn endpoint_row(id: u64) -> laravel::Result<EndpointRow> {
    db::query!(
        "SELECT id, team_id, url, events::text AS events, secret, enabled, failure_count \
         FROM webhook_endpoints WHERE id = {id}"
    )
    .select_one_as::<EndpointRow>()
    .await?
    .ok_or_else(|| laravel::Error::msg(format!("missing webhook endpoint {id}")))
}

async fn endpoint_rows(team_id: u64) -> laravel::Result<Vec<EndpointRow>> {
    db::query!(
        "SELECT id, team_id, url, events::text AS events, secret, enabled, failure_count \
         FROM webhook_endpoints WHERE team_id = {team_id} ORDER BY id"
    )
    .select_as::<EndpointRow>()
    .await
}

async fn endpoint_id_by_url(team: &Team, url: &str) -> laravel::Result<u64> {
    let team_id = team.id;
    let url = url.to_owned();

    db::query!("SELECT id FROM webhook_endpoints WHERE team_id = {team_id} AND url = {url}")
        .scalar::<u64>()
        .await?
        .ok_or_else(|| laravel::Error::msg(format!("no endpoint for {url}")))
}

#[derive(Debug, Clone, db::FromRow)]
struct DeliveryRow {
    id: u64,
    event: String,
    payload: String,
    status: String,
    attempts: i64,
    response_status: Option<i64>,
    error: Option<String>,
    last_attempt_at: Option<laravel::time::Timestamp>,
}

impl DeliveryRow {
    fn payload_value(&self) -> Value {
        serde_json::from_str(&self.payload).expect("payload is JSON")
    }
}

async fn delivery_rows(endpoint_id: u64) -> laravel::Result<Vec<DeliveryRow>> {
    db::query!(
        "SELECT id, event, payload::text AS payload, status::text AS status, attempts, \
         response_status, error, last_attempt_at \
         FROM webhook_deliveries WHERE endpoint_id = {endpoint_id} ORDER BY id"
    )
    .select_as::<DeliveryRow>()
    .await
}

async fn latest_delivery(endpoint_id: u64) -> laravel::Result<DeliveryRow> {
    delivery_rows(endpoint_id)
        .await?
        .pop()
        .ok_or_else(|| laravel::Error::msg(format!("no delivery for endpoint {endpoint_id}")))
}

async fn delivery_count(endpoint_id: u64) -> laravel::Result<u64> {
    db::query!("SELECT COUNT(*) FROM webhook_deliveries WHERE endpoint_id = {endpoint_id}")
        .scalar::<i64>()
        .await?
        .map(|count| u64::try_from(count).unwrap())
        .ok_or_else(|| laravel::Error::msg("no delivery count"))
}

async fn create_endpoint(
    app: &Application,
    user: &User,
    team: &Team,
    url: &str,
    enabled: bool,
) -> laravel::Result<u64> {
    let mut form: Vec<(&str, &str)> = vec![("url", url), ("events[]", "member.removed")];
    if enabled {
        form.push(("enabled", "1"));
    }

    app.post(webhooks_path(team))
        .acting_as(user)
        .from(&webhooks_path(team))
        .form(form)
        .await
        .assert_redirect_to(webhooks_path(team))
        .assert_session_has("status", "The webhook endpoint has been created.");

    endpoint_id_by_url(team, url).await
}

async fn queue_test_delivery(app: &Application, user: &User, team: &Team, endpoint_id: u64) -> laravel::Result<u64> {
    let queue = queue::fake();

    app.post(test_path(team, endpoint_id))
        .acting_as(user)
        .await
        .assert_redirect_to(webhooks_path(team))
        .assert_session_has("status", "A test webhook has been queued.");

    let id = latest_delivery(endpoint_id).await?.id;
    queue.assert_pushed_times::<DeliverWebhook>(1);
    queue.assert_pushed_where::<DeliverWebhook>(|job| job.delivery_id == id);

    Ok(id)
}

async fn set_enabled(endpoint_id: u64, enabled: bool) -> laravel::Result<()> {
    db::query!("UPDATE webhook_endpoints SET enabled = {enabled} WHERE id = {endpoint_id}")
        .statement()
        .await?;

    Ok(())
}

async fn set_failure_count(endpoint_id: u64, failure_count: i64) -> laravel::Result<()> {
    db::query!("UPDATE webhook_endpoints SET failure_count = {failure_count} WHERE id = {endpoint_id}")
        .statement()
        .await?;

    Ok(())
}

async fn set_events(endpoint_id: u64, events: &[&str]) -> laravel::Result<()> {
    let events = serde_json::to_string(events).unwrap();

    db::query!("UPDATE webhook_endpoints SET events = {events}::jsonb WHERE id = {endpoint_id}")
        .statement()
        .await?;

    Ok(())
}

fn assert_timestamp_in_window(value: &Value, before: i64, after: i64) {
    let timestamp = serde_json::from_value::<laravel::time::Timestamp>(value.clone())
        .unwrap_or_else(|error| panic!("created_at is not an RFC 3339 timestamp: {error}: {value}"));
    let seconds = timestamp.as_second();
    assert!(
        seconds >= before && seconds <= after,
        "created_at {seconds} is not between {before} and {after}"
    );
}

fn assert_payload(actual: &Value, id: u64, event: &str, data: Value, before: i64, after: i64) {
    let object = actual.as_object().expect("payload is an object");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["created_at", "data", "event", "id"], "payload: {actual}");
    assert_eq!(actual["id"], id);
    assert_eq!(actual["event"], event);
    assert_eq!(actual["data"], data);
    assert_timestamp_in_window(&actual["created_at"], before, after);
}

fn expected_signature(secret: &str, timestamp: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(body);
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    format!("sha256={hex}")
}

fn assert_disabled_email(sent: &mail::Email, owner: &User, team: &Team, app_url: &str, locale: &str) {
    assert!(sent.has_to(&owner.email), "email is not addressed to {}", owner.email);
    assert_eq!(sent.to()[0].locale(), Some(locale), "the email uses the owner's locale");
    assert_eq!(sent.subject(), "A webhook endpoint was turned off");

    let url = format!("{app_url}/teams/{}/webhooks", team.id);
    let paragraph = format!(
        "A webhook endpoint for {} stopped working after repeated failures and was turned off.",
        team.name
    );
    let html = sent.html().expect("the email has an HTML part");
    let text = sent.text().expect("the email has a text part");
    for (kind, body) in [("html", html), ("text", text)] {
        assert!(
            body.contains("Webhook endpoint turned off"),
            "{kind} is missing the heading"
        );
        assert!(body.contains(&paragraph), "{kind} is missing the paragraph");
        assert!(body.contains("Open webhooks"), "{kind} is missing the button");
        assert!(body.contains(&url), "{kind} is missing the link {url}");
    }
}

#[laravel::test]
async fn a_team_member_opens_the_webhooks_page(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let page = app.get(webhooks_path(&acme)).acting_as(&ada).await;
    page.assert_ok().assert_head().title(&page_title("Webhooks"));
    let inertia = page.assert_inertia();
    inertia
        .component("teams/Webhooks")
        .equals("endpoints", json!([]))
        .equals("available_events", json!(["member.removed"]));
    assert_only_page_props(&inertia, &["endpoints", "available_events"]);

    Ok(())
}

#[laravel::test]
async fn an_endpoint_is_created_with_an_encrypted_secret(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let url = "https://example.com/hook";

    app.post(webhooks_path(&acme))
        .acting_as(&ada)
        .from(&webhooks_path(&acme))
        .form([
            ("url", url),
            ("events[]", "member.removed"),
            ("enabled", "1"),
            ("secret", "attacker-secret"),
            ("id", "424242"),
            ("team_id", "999"),
            ("failure_count", "7"),
        ])
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "The webhook endpoint has been created.");

    let rows = endpoint_rows(acme.id).await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.team_id, acme.id);
    assert_eq!(row.url, url);
    assert_eq!(row.event_list(), vec!["member.removed"]);
    assert!(row.enabled);
    assert_eq!(row.failure_count, 0);
    assert!(row.id != 424242, "a submitted id was used");
    assert!(
        !row.secret.starts_with("whsec_"),
        "the secret column holds plaintext: {}",
        row.secret
    );

    let page = app.get(webhooks_path(&acme)).acting_as(&ada).await;
    let inertia = page.assert_inertia();
    let endpoints = inertia.page().props["endpoints"]
        .as_array()
        .expect("endpoints is a list")
        .clone();
    assert_eq!(endpoints.len(), 1);
    let displayed = endpoints[0].as_object().expect("endpoint is an object");
    let mut keys: Vec<&str> = displayed.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["enabled", "events", "id", "secret", "url"]);
    let secret = displayed["secret"].as_str().expect("secret is a string").to_owned();
    assert!(secret.starts_with("whsec_"), "secret: {secret}");
    assert_ne!(row.secret, secret, "the stored secret is not encrypted");
    assert_eq!(
        endpoints[0],
        json!({
            "id": row.id,
            "url": url,
            "events": ["member.removed"],
            "enabled": true,
            "secret": secret,
        })
    );

    let model = WebhookEndpoint::find(row.id).await?.expect("the endpoint loads");
    assert_eq!(model.secret.to_string(), secret);

    Ok(())
}

#[laravel::test]
async fn a_member_and_an_owner_can_add_and_change_endpoints(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    app.get(webhooks_path(&acme))
        .acting_as(&grace)
        .await
        .assert_ok()
        .assert_inertia()
        .component("teams/Webhooks");

    app.post(webhooks_path(&acme))
        .acting_as(&grace)
        .from(&webhooks_path(&acme))
        .form([
            ("url", "https://example.com/hook"),
            ("events[]", "member.removed"),
            ("enabled", "1"),
        ])
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "The webhook endpoint has been created.");

    let id = endpoint_id_by_url(&acme, "https://example.com/hook").await?;

    app.post(endpoint_path(&acme, id))
        .acting_as(&ada)
        .form([
            ("url", "https://example.com/changed"),
            ("events[]", "member.removed"),
            ("enabled", "1"),
        ])
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "The webhook endpoint has been saved.");

    let row = endpoint_row(id).await?;
    assert_eq!(row.url, "https://example.com/changed");
    assert!(row.enabled);

    Ok(())
}

#[laravel::test]
async fn an_endpoint_is_changed_without_changing_its_secret(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let id = create_endpoint(&app, &ada, &acme, "https://example.com/hook", true).await?;
    set_failure_count(id, 2).await?;
    let before = endpoint_row(id).await?;

    app.post(endpoint_path(&acme, id))
        .acting_as(&ada)
        .form([("url", "https://example.com/hook2"), ("events[]", "member.removed")])
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "The webhook endpoint has been saved.");

    let after = endpoint_row(id).await?;
    assert_eq!(after.url, "https://example.com/hook2");
    assert!(!after.enabled);
    assert_eq!(after.secret, before.secret);
    assert_eq!(after.failure_count, before.failure_count);
    assert_eq!(after.event_list(), vec!["member.removed"]);

    let page = app.get(edit_path(&acme, id)).acting_as(&ada).await;
    page.assert_ok().assert_head().title(&page_title("Edit webhook"));
    page.assert_inertia()
        .component("teams/WebhookEdit")
        .equals(
            "endpoint",
            json!({
                "id": id,
                "url": "https://example.com/hook2",
                "events": ["member.removed"],
                "enabled": false,
            }),
        )
        .equals("available_events", json!(["member.removed"]));

    Ok(())
}

#[laravel::test]
async fn a_test_delivery_is_queued_even_for_a_disabled_endpoint(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let id = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    set_enabled(id, false).await?;

    let queue = queue::fake();
    let before = laravel::now().timestamp().as_second();
    app.post(test_path(&acme, id))
        .acting_as(&ada)
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "A test webhook has been queued.");
    let after = laravel::now().timestamp().as_second();

    let deliveries = delivery_rows(id).await?;
    assert_eq!(deliveries.len(), 1);
    let delivery = &deliveries[0];
    assert_eq!(delivery.event, "webhook.test");
    assert_eq!(delivery.status, "queued");
    assert_eq!(delivery.attempts, 0);
    assert_eq!(delivery.response_status, None);
    assert_eq!(delivery.error, None);
    assert_eq!(delivery.last_attempt_at, None);
    assert_payload(
        &delivery.payload_value(),
        delivery.id,
        "webhook.test",
        json!({ "team_id": acme.id, "endpoint_id": id }),
        before,
        after,
    );

    queue.assert_pushed_times::<DeliverWebhook>(1);
    queue.assert_pushed_where::<DeliverWebhook>(|job| job.delivery_id == delivery.id);

    Ok(())
}

#[laravel::test]
async fn an_endpoint_is_deleted_with_its_deliveries(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let id = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    let other = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/other", true).await?;
    queue_test_delivery(&app, &ada, &acme, id).await?;
    assert_eq!(delivery_count(id).await?, 1);

    let response = app.delete(endpoint_path(&acme, other)).acting_as(&outsider).await;
    assert_not_found(&response);
    assert_eq!(endpoint_row(other).await?.id, other);

    app.delete(endpoint_path(&acme, id))
        .acting_as(&ada)
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "The webhook endpoint has been deleted.");

    assert_eq!(endpoint_rows(acme.id).await?.len(), 1);
    assert_eq!(delivery_count(id).await?, 0);
    app.get(webhooks_path(&acme))
        .acting_as(&ada)
        .await
        .assert_inertia()
        .has_count("endpoints", 1)
        .equals("endpoints.0.id", other);

    Ok(())
}

#[laravel::test]
async fn invalid_url_gives_the_exact_field_errors(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let list = webhooks_path(&acme);
    let long_url = format!("https://example.com/{}", "a".repeat(2029));
    assert_eq!(long_url.len(), 2049);
    let cases = [
        ("", "The url field is required."),
        ("not-a-url", "The url field must be a valid URL."),
        ("ftp://example.com/hook", "The url field must be a valid URL."),
        (
            long_url.as_str(),
            "The url field must not be greater than 2048 characters.",
        ),
    ];

    for (url, message) in cases {
        let response = app
            .post(&list)
            .acting_as(&ada)
            .from(&list)
            .form([("url", url), ("events[]", "member.removed"), ("enabled", "1")])
            .await;
        response.assert_redirect_to(&list);
        assert_eq!(session_errors(&response), json!({ "url": [message] }), "url={url:?}");
        assert!(
            endpoint_rows(acme.id).await?.is_empty(),
            "url={url:?} added an endpoint"
        );
    }

    let id = create_endpoint(&app, &ada, &acme, "https://example.com/original", true).await?;
    set_failure_count(id, 2).await?;
    let before = endpoint_row(id).await?;
    let edit = edit_path(&acme, id);

    for (url, message) in cases {
        let response = app
            .post(endpoint_path(&acme, id))
            .acting_as(&ada)
            .from(&edit)
            .form([("url", url), ("events[]", "member.removed"), ("enabled", "1")])
            .await;
        response.assert_redirect_to(&edit);
        assert_eq!(session_errors(&response), json!({ "url": [message] }), "url={url:?}");
        let after = endpoint_row(id).await?;
        assert_eq!(after.url, before.url);
        assert_eq!(after.events, before.events);
        assert_eq!(after.secret, before.secret);
        assert_eq!(after.enabled, before.enabled);
        assert_eq!(after.failure_count, before.failure_count);
    }

    Ok(())
}

#[laravel::test]
async fn invalid_events_give_the_exact_field_errors(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let list = webhooks_path(&acme);
    let empty: Vec<(&str, &str)> = vec![("url", "https://example.com/hook"), ("enabled", "1")];
    let unknown = [
        ("url", "https://example.com/hook"),
        ("events[]", "member.created"),
        ("enabled", "1"),
    ];

    for (form, message) in [
        (empty.clone(), "Choose at least one event."),
        (unknown.to_vec(), "The selected events is invalid."),
    ] {
        let response = app.post(&list).acting_as(&ada).from(&list).form(form).await;
        response.assert_redirect_to(&list);
        assert_eq!(session_errors(&response), json!({ "events": [message] }));
        assert!(endpoint_rows(acme.id).await?.is_empty());
    }

    let id = create_endpoint(&app, &ada, &acme, "https://example.com/original", true).await?;
    set_failure_count(id, 2).await?;
    let before = endpoint_row(id).await?;
    let edit = edit_path(&acme, id);

    for (form, message) in [
        (empty, "Choose at least one event."),
        (unknown.to_vec(), "The selected events is invalid."),
    ] {
        let response = app
            .post(endpoint_path(&acme, id))
            .acting_as(&ada)
            .from(&edit)
            .form(form)
            .await;
        response.assert_redirect_to(&edit);
        assert_eq!(session_errors(&response), json!({ "events": [message] }));
        let after = endpoint_row(id).await?;
        assert_eq!(after.url, before.url);
        assert_eq!(after.events, before.events);
        assert_eq!(after.secret, before.secret);
        assert_eq!(after.enabled, before.enabled);
        assert_eq!(after.failure_count, before.failure_count);
    }

    Ok(())
}

#[laravel::test]
async fn a_user_of_another_team_gets_404_on_every_webhook_route(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let beta = Team::factory().named("Beta").owner(&outsider).create().await?;
    let acme_endpoint = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    let beta_endpoint = create_endpoint(&app, &outsider, &beta, "https://93.184.216.34/beta", true).await?;
    let before = endpoint_row(acme_endpoint).await?;

    let valid_form = [
        ("url", "https://93.184.216.34/new"),
        ("events[]", "member.removed"),
        ("enabled", "1"),
    ];
    let list = webhooks_path(&acme);
    let edit = edit_path(&acme, acme_endpoint);

    assert_not_found(&app.get(&list).acting_as(&outsider).await);
    assert_not_found(&app.post(&list).acting_as(&outsider).form(valid_form).await);
    assert_not_found(&app.get(&edit).acting_as(&outsider).await);
    assert_not_found(
        &app.post(endpoint_path(&acme, acme_endpoint))
            .acting_as(&outsider)
            .form(valid_form)
            .await,
    );
    assert_not_found(
        &app.delete(endpoint_path(&acme, acme_endpoint))
            .acting_as(&outsider)
            .await,
    );
    assert_not_found(&app.post(test_path(&acme, acme_endpoint)).acting_as(&outsider).await);

    // A member of Acme using an endpoint of another team gets 404.
    assert_not_found(&app.get(edit_path(&acme, beta_endpoint)).acting_as(&ada).await);
    assert_not_found(
        &app.post(endpoint_path(&acme, beta_endpoint))
            .acting_as(&ada)
            .form(valid_form)
            .await,
    );
    assert_not_found(&app.delete(endpoint_path(&acme, beta_endpoint)).acting_as(&ada).await);
    assert_not_found(&app.post(test_path(&acme, beta_endpoint)).acting_as(&ada).await);

    // Unknown and non-numeric endpoint IDs get 404.
    for id in ["999999999", "abc"] {
        assert_not_found(
            &app.get(format!("/teams/{}/webhooks/{id}/edit", acme.id))
                .acting_as(&ada)
                .await,
        );
        assert_not_found(
            &app.post(format!("/teams/{}/webhooks/{id}", acme.id))
                .acting_as(&ada)
                .form(valid_form)
                .await,
        );
        assert_not_found(
            &app.delete(format!("/teams/{}/webhooks/{id}", acme.id))
                .acting_as(&ada)
                .await,
        );
        assert_not_found(
            &app.post(format!("/teams/{}/webhooks/{id}/test", acme.id))
                .acting_as(&ada)
                .await,
        );
    }

    let after = endpoint_row(acme_endpoint).await?;
    assert_eq!(after.url, before.url);
    assert_eq!(after.events, before.events);
    assert_eq!(after.enabled, before.enabled);
    assert_eq!(after.secret, before.secret);
    assert_eq!(endpoint_rows(acme.id).await?.len(), 1);
    assert_eq!(delivery_count(acme_endpoint).await?, 0);
    assert_eq!(delivery_count(beta_endpoint).await?, 0);
    assert_eq!(endpoint_row(beta_endpoint).await?.url, "https://93.184.216.34/beta");

    Ok(())
}

#[laravel::test]
async fn guests_and_unverified_users_are_redirected_from_webhook_routes(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let unverified = User::factory().unverified().create().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let id = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    let routes: [(&str, String); 6] = [
        ("GET", webhooks_path(&acme)),
        ("POST", webhooks_path(&acme)),
        ("GET", edit_path(&acme, id)),
        ("POST", endpoint_path(&acme, id)),
        ("DELETE", endpoint_path(&acme, id)),
        ("POST", test_path(&acme, id)),
    ];
    let form = [
        ("url", "https://93.184.216.34/changed"),
        ("events[]", "member.removed"),
        ("enabled", "1"),
    ];
    let before = endpoint_row(id).await?;

    for (method, path) in &routes {
        assert_redirect_for_guest(&app, method, path, form, None, "/login").await;
        assert_redirect_for_guest(&app, method, path, form, Some(&unverified), "/verify-email").await;
    }

    let after = endpoint_row(id).await?;
    assert_eq!(after.url, before.url);
    assert_eq!(after.events, before.events);
    assert_eq!(after.enabled, before.enabled);
    assert_eq!(after.secret, before.secret);
    assert_eq!(delivery_count(id).await?, 0);

    Ok(())
}

async fn assert_redirect_for_guest(
    app: &Application,
    method: &str,
    path: &str,
    form: [(&str, &str); 3],
    user: Option<&User>,
    target: &str,
) {
    let request = match method {
        "GET" => app.get(path),
        "POST" => app.post(path).form(form),
        "DELETE" => app.delete(path),
        _ => unreachable!("unexpected method {method}"),
    };
    let response = match user {
        Some(user) => request.acting_as(user).await,
        None => request.await,
    };
    response.assert_redirect_to(target);
}

#[laravel::test]
async fn member_removed_delivers_a_signed_post_to_a_subscribed_endpoint(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let endpoint_id = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    let secret = WebhookEndpoint::find(endpoint_id)
        .await?
        .expect("the endpoint loads")
        .secret
        .to_string();
    let http = client::fake().with("*", 200);

    let before = laravel::now().timestamp().as_second();
    app.delete(format!("/teams/{}/members/{}", acme.id, grace.id))
        .acting_as(&ada)
        .await
        .assert_redirect_to(format!("/teams/{}/members", acme.id))
        .assert_session_has("status", "The member has been removed.");
    let after = laravel::now().timestamp().as_second();

    let deliveries = delivery_rows(endpoint_id).await?;
    assert_eq!(deliveries.len(), 1);
    let delivery = &deliveries[0];
    assert_eq!(delivery.event, "member.removed");
    assert_eq!(delivery.status, "succeeded");
    assert_eq!(delivery.attempts, 1);
    assert_eq!(delivery.response_status, Some(200));
    assert_eq!(delivery.error, None);
    assert!(delivery.last_attempt_at.is_some());
    assert_eq!(endpoint_row(endpoint_id).await?.failure_count, 0);
    assert_payload(
        &delivery.payload_value(),
        delivery.id,
        "member.removed",
        json!({ "team_id": acme.id, "user_id": grace.id }),
        before,
        after,
    );

    http.assert_sent_count(1);
    let requests = http.sent();
    let request = &requests[0];
    assert_eq!(request.method(), &Method::POST);
    assert_eq!(request.url(), SUBSCRIBED_URL);
    assert_eq!(request.header("content-type"), Some("application/json"));
    let expected_id = delivery.id.to_string();
    assert_eq!(request.header("x-webhook-id"), Some(expected_id.as_str()));
    assert_eq!(request.header("x-webhook-event"), Some("member.removed"));
    let timestamp = request.header("x-webhook-timestamp").expect("a timestamp header");
    let seconds: i64 = timestamp.parse().expect("the timestamp is decimal Unix seconds");
    assert!(
        seconds >= before && seconds <= after,
        "timestamp {seconds} is not between {before} and {after}"
    );
    let body = request.body();
    let expected_body = serde_json::to_string(&delivery.payload_value()).unwrap();
    assert_eq!(body, expected_body.as_bytes());
    let signature = request.header("x-webhook-signature").expect("a signature header");
    assert_eq!(signature, expected_signature(&secret, timestamp, body));

    assert_docs();

    Ok(())
}

fn assert_docs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !root.join("docs/webhooks.md").exists(),
        "docs/webhooks.md must not exist; the steps are in README.md"
    );
    let readme = fs::read_to_string(root.join("README.md")).expect("README.md exists");
    let marker = "## Webhook signature verification";
    let section = readme
        .split_once(marker)
        .map(|(_, rest)| rest.split_once("\n## ").map_or(rest, |(section, _)| section))
        .unwrap_or_else(|| panic!("README.md has no `{marker}` section"));
    for expected in [
        "X-Webhook-Id",
        "X-Webhook-Event",
        "X-Webhook-Timestamp",
        "X-Webhook-Signature",
        "Content-Type",
        "300 seconds",
        "timestamp + \".\" + body",
        "timingSafeEqual",
        "createHmac",
        "node:crypto",
        "raw request body",
    ] {
        assert!(
            section.contains(expected),
            "the README webhook section is missing `{expected}`"
        );
    }
    for step in 1..=7 {
        assert!(
            section.contains(&format!("\n{step}. ")),
            "the README webhook section is missing step {step}"
        );
    }
}

#[laravel::test]
async fn only_enabled_subscribed_endpoints_of_the_event_team_get_deliveries(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let beta = Team::factory().named("Beta").owner(&outsider).create().await?;

    let enabled = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/enabled", true).await?;
    let disabled = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/disabled", true).await?;
    set_enabled(disabled, false).await?;
    let other_team = create_endpoint(&app, &outsider, &beta, "https://93.184.216.34/other", true).await?;
    let not_subscribed = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/test-only", true).await?;
    set_events(not_subscribed, &["webhook.test"]).await?;

    let queue = queue::fake();
    let http = client::fake().with("*", 200);

    MemberRemoved {
        team_id: acme.id,
        user_id: ada.id,
    }
    .dispatch()
    .await?;

    let rows = delivery_rows(enabled).await?;
    assert_eq!(rows.len(), 1, "the enabled subscribed endpoint gets one delivery");
    assert_eq!(rows[0].event, "member.removed");
    queue.assert_pushed_times::<DeliverWebhook>(1);
    queue.assert_pushed_where::<DeliverWebhook>(|job| job.delivery_id == rows[0].id);

    for endpoint_id in [disabled, other_team, not_subscribed] {
        assert_eq!(
            delivery_count(endpoint_id).await?,
            0,
            "endpoint {endpoint_id} got a delivery"
        );
    }
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_delivery_uses_safe_http_and_fails_for_a_blocked_url_or_redirect(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    // A blocked address is refused before any request is sent.
    let blocked_url = "http://169.254.169.254/latest/meta-data/";
    let blocked = create_endpoint(&app, &ada, &acme, blocked_url, true).await?;
    let blocked_delivery = queue_test_delivery(&app, &ada, &acme, blocked).await?;
    let http = client::fake();
    app.job(DeliverWebhook {
        delivery_id: blocked_delivery,
    })
    .attempt(1)
    .await
    .assert_released_after(10.seconds());
    http.assert_nothing_sent();
    let row = latest_delivery(blocked).await?;
    assert_eq!(row.status, "failed");
    assert_eq!(row.attempts, 1);
    assert_eq!(row.response_status, None);
    assert_eq!(row.error.as_deref(), Some("The URL is not allowed."));
    assert!(row.last_attempt_at.is_some());
    assert_eq!(endpoint_row(blocked).await?.failure_count, 1);
    drop(http);

    // A redirect response is refused and recorded.
    let redirect_url = "https://93.184.216.34/redirect";
    let redirected = create_endpoint(&app, &ada, &acme, redirect_url, true).await?;
    let redirect_delivery = queue_test_delivery(&app, &ada, &acme, redirected).await?;
    let http = client::fake().with(
        "*",
        client::response()
            .status(302)
            .header("Location", "https://93.184.216.34/elsewhere"),
    );
    app.job(DeliverWebhook {
        delivery_id: redirect_delivery,
    })
    .attempt(1)
    .await
    .assert_released_after(10.seconds());
    http.assert_sent_count(1);
    let row = latest_delivery(redirected).await?;
    assert_eq!(row.status, "failed");
    assert_eq!(row.attempts, 1);
    assert_eq!(row.response_status, None);
    assert_eq!(
        row.error.as_deref(),
        Some("The URL redirected, and redirects are not followed.")
    );
    assert!(row.last_attempt_at.is_some());
    assert_eq!(endpoint_row(redirected).await?.failure_count, 1);

    Ok(())
}

#[laravel::test]
async fn a_deleted_or_disabled_endpoint_stops_a_delivery(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let http = client::fake().with("*", 200);

    // Deleted endpoint: the delivery cascades away and the job does nothing.
    let deleted = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/deleted", true).await?;
    let deleted_delivery = queue_test_delivery(&app, &ada, &acme, deleted).await?;
    app.delete(endpoint_path(&acme, deleted))
        .acting_as(&ada)
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "The webhook endpoint has been deleted.");
    app.job(DeliverWebhook {
        delivery_id: deleted_delivery,
    })
    .await
    .assert_succeeded();
    http.assert_nothing_sent();
    assert_eq!(delivery_count(deleted).await?, 0);

    // Disabled endpoint: no request, no attempt increment, no release and no email.
    let mail = mail::fake();
    let disabled = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/disabled", true).await?;
    let disabled_delivery = queue_test_delivery(&app, &ada, &acme, disabled).await?;
    set_failure_count(disabled, 2).await?;
    set_enabled(disabled, false).await?;
    app.job(DeliverWebhook {
        delivery_id: disabled_delivery,
    })
    .attempt(1)
    .await
    .assert_succeeded();
    http.assert_nothing_sent();
    let row = latest_delivery(disabled).await?;
    assert_eq!(row.status, "failed");
    assert_eq!(row.attempts, 0);
    assert_eq!(row.response_status, None);
    assert_eq!(row.error.as_deref(), Some("The webhook endpoint is disabled."));
    assert!(row.last_attempt_at.is_some());
    let endpoint = endpoint_row(disabled).await?;
    assert!(!endpoint.enabled);
    assert_eq!(endpoint.failure_count, 2);
    mail.assert_not_sent::<WebhookDisabled>();

    Ok(())
}

#[laravel::test]
async fn a_failed_first_attempt_is_released_after_ten_seconds(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let endpoint = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    let delivery = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
    let http = client::fake().with("*", 500);
    let mail = mail::fake();

    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(1)
        .await
        .assert_released_after(10.seconds());
    http.assert_sent_count(1);

    let row = latest_delivery(endpoint).await?;
    assert_eq!(row.status, "failed");
    assert_eq!(row.attempts, 1);
    assert_eq!(row.response_status, Some(500));
    assert_eq!(row.error, None);
    assert!(row.last_attempt_at.is_some());
    let row_endpoint = endpoint_row(endpoint).await?;
    assert_eq!(row_endpoint.failure_count, 1);
    assert!(row_endpoint.enabled);
    mail.assert_not_sent::<WebhookDisabled>();

    Ok(())
}

#[laravel::test]
async fn the_second_failure_waits_sixty_seconds_and_a_success_resets(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let mail = mail::fake();

    // 500 then 500: attempt 1 waits 10 seconds, attempt 2 waits 60 seconds.
    {
        let endpoint = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/two-failures", true).await?;
        let delivery = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
        let http = client::fake().with("*", 500);

        app.job(DeliverWebhook { delivery_id: delivery })
            .attempt(1)
            .await
            .assert_released_after(10.seconds());
        let row = latest_delivery(endpoint).await?;
        assert_eq!(row.attempts, 1);
        assert_eq!(endpoint_row(endpoint).await?.failure_count, 1);

        app.job(DeliverWebhook { delivery_id: delivery })
            .attempt(2)
            .await
            .assert_released_after(60.seconds());
        let row = latest_delivery(endpoint).await?;
        assert_eq!(row.status, "failed");
        assert_eq!(row.attempts, 2);
        assert_eq!(row.response_status, Some(500));
        let endpoint = endpoint_row(endpoint).await?;
        assert_eq!(endpoint.failure_count, 2);
        assert!(endpoint.enabled);
        http.assert_sent_count(2);
    }

    // 500 then 200: attempt 2 succeeds, resets the failure count and does not release.
    {
        let endpoint = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/second-success", true).await?;
        let delivery = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
        let http = client::fake().with("*", client::sequence().push(500).push(200));

        app.job(DeliverWebhook { delivery_id: delivery })
            .attempt(1)
            .await
            .assert_released_after(10.seconds());
        assert_eq!(endpoint_row(endpoint).await?.failure_count, 1);

        app.job(DeliverWebhook { delivery_id: delivery })
            .attempt(2)
            .await
            .assert_succeeded();
        let row = latest_delivery(endpoint).await?;
        assert_eq!(row.status, "succeeded");
        assert_eq!(row.attempts, 2);
        assert_eq!(row.response_status, Some(200));
        assert_eq!(endpoint_row(endpoint).await?.failure_count, 0);
        http.assert_sent_count(2);
    }

    // 500, 500 then 200 on attempt 3: attempt 3 succeeds and resets the failure count.
    {
        let endpoint = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/third-success", true).await?;
        let delivery = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
        let http = client::fake().with("*", client::sequence().push(500).push(500).push(200));

        app.job(DeliverWebhook { delivery_id: delivery })
            .attempt(1)
            .await
            .assert_released_after(10.seconds());
        app.job(DeliverWebhook { delivery_id: delivery })
            .attempt(2)
            .await
            .assert_released_after(60.seconds());
        assert_eq!(endpoint_row(endpoint).await?.failure_count, 2);

        app.job(DeliverWebhook { delivery_id: delivery })
            .attempt(3)
            .await
            .assert_succeeded();
        let row = latest_delivery(endpoint).await?;
        assert_eq!(row.status, "succeeded");
        assert_eq!(row.attempts, 3);
        assert_eq!(row.response_status, Some(200));
        assert_eq!(endpoint_row(endpoint).await?.failure_count, 0);
        http.assert_sent_count(3);
    }

    mail.assert_not_sent::<WebhookDisabled>();

    Ok(())
}

#[laravel::test]
async fn a_safe_http_error_is_logged_without_a_response_status(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let endpoint = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    let delivery = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
    let secret = endpoint_row(endpoint).await?.secret;
    let http = client::fake().with("*", client::failed_connection());
    let mail = mail::fake();

    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(1)
        .await
        .assert_released_after(10.seconds());
    http.assert_sent_count(1);

    let row = latest_delivery(endpoint).await?;
    assert_eq!(row.status, "failed");
    assert_eq!(row.attempts, 1);
    assert_eq!(row.response_status, None);
    let error = row.error.as_deref().expect("the failure has an error text");
    assert_eq!(error, "The request could not be sent.");
    assert!(!error.contains("93.184.216.34"));
    assert!(!error.contains(SUBSCRIBED_URL));
    assert!(!error.contains(&secret));
    assert!(row.last_attempt_at.is_some());
    let endpoint = endpoint_row(endpoint).await?;
    assert_eq!(endpoint.failure_count, 1);
    assert!(endpoint.enabled);
    mail.assert_not_sent::<WebhookDisabled>();

    Ok(())
}

#[laravel::test]
async fn a_succeeded_delivery_is_not_sent_again(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let endpoint = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    let delivery = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
    let http = client::fake().with("*", 200);

    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(1)
        .await
        .assert_succeeded();
    http.assert_sent_count(1);
    let before = latest_delivery(endpoint).await?;
    let endpoint_before = endpoint_row(endpoint).await?;

    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(1)
        .await
        .assert_succeeded();
    http.assert_sent_count(1);
    let after = latest_delivery(endpoint).await?;
    assert_eq!(after.status, "succeeded");
    assert_eq!(after.attempts, 1);
    assert_eq!(after.response_status, Some(200));
    assert_eq!(after.error, None);
    assert_eq!(after.last_attempt_at, before.last_attempt_at);
    let endpoint_after = endpoint_row(endpoint).await?;
    assert_eq!(endpoint_after.secret, endpoint_before.secret);
    assert_eq!(endpoint_after.failure_count, endpoint_before.failure_count);
    assert_eq!(endpoint_after.enabled, endpoint_before.enabled);

    Ok(())
}

#[laravel::test]
async fn three_failed_attempts_turn_the_endpoint_off_and_email_the_owners(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let bea = bea().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .owner(&bea)
        .member(&grace)
        .create()
        .await?;
    let endpoint = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    let delivery = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
    let http = client::fake().with("*", 500);
    let mail = mail::fake();
    let app_url = laravel::config().app.url.trim_end_matches('/').to_owned();

    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(1)
        .await
        .assert_released_after(10.seconds());
    assert_eq!(endpoint_row(endpoint).await?.failure_count, 1);
    mail.assert_not_sent::<WebhookDisabled>();

    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(2)
        .await
        .assert_released_after(60.seconds());
    assert_eq!(endpoint_row(endpoint).await?.failure_count, 2);
    mail.assert_not_sent::<WebhookDisabled>();

    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(3)
        .await
        .assert_succeeded();

    let row = latest_delivery(endpoint).await?;
    assert_eq!(row.status, "failed");
    assert_eq!(row.attempts, 3);
    assert_eq!(row.response_status, Some(500));
    let endpoint_row = endpoint_row(endpoint).await?;
    assert!(!endpoint_row.enabled);
    assert_eq!(endpoint_row.failure_count, 3);

    let queued = mail.queued::<WebhookDisabled>();
    assert_eq!(queued.len(), 2, "one email for each owner");
    for owner in [&ada, &bea] {
        let sent = queued
            .iter()
            .find(|sent| sent.has_to(&owner.email))
            .unwrap_or_else(|| panic!("no WebhookDisabled email to {}", owner.email));
        let locale = if owner.id == ada.id { "en" } else { "de" };
        assert_disabled_email(sent, owner, &acme, &app_url, locale);
        assert_eq!(sent.mailable().team_name, acme.name);
        assert_eq!(
            sent.mailable().webhooks_url,
            format!("{app_url}/teams/{}/webhooks", acme.id)
        );
    }
    assert!(
        queued.iter().all(|sent| !sent.has_to(&grace.email)),
        "a member received the owner email"
    );

    // A later delivery for the disabled endpoint sends no request and no email.
    app.post(test_path(&acme, endpoint))
        .acting_as(&ada)
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "A test webhook has been queued.");
    http.assert_sent_count(3);
    let later = latest_delivery(endpoint).await?;
    assert_ne!(later.id, delivery);
    assert_eq!(later.status, "failed");
    assert_eq!(later.attempts, 0);
    assert_eq!(later.error.as_deref(), Some("The webhook endpoint is disabled."));
    assert_eq!(mail.queued::<WebhookDisabled>().len(), 2);

    Ok(())
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct LifecycleRow {
    scope_type: String,
    scope_id: u64,
    kind: String,
    period: String,
}

async fn webhook_lifecycle_rows() -> laravel::Result<Vec<LifecycleRow>> {
    db::query!(
        "SELECT scope_type::text AS scope_type, scope_id, kind, period \
         FROM lifecycle_emails WHERE kind = 'webhook_disabled' ORDER BY period"
    )
    .select_as::<LifecycleRow>()
    .await
}

async fn fail_three_times(app: &Application, user: &User, team: &Team, endpoint: u64) -> laravel::Result<()> {
    let delivery = queue_test_delivery(app, user, team, endpoint).await?;
    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(1)
        .await
        .assert_released_after(10.seconds());
    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(2)
        .await
        .assert_released_after(60.seconds());
    app.job(DeliverWebhook { delivery_id: delivery })
        .attempt(3)
        .await
        .assert_succeeded();

    Ok(())
}

#[laravel::test]
async fn the_turn_off_email_is_at_most_once_a_team_day(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let _http = client::fake().with("*", 500);
    let mail = mail::fake();
    let today = laravel::now().format("%Y-%m-%d").to_string();

    let first = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/first", true).await?;
    fail_three_times(&app, &ada, &acme, first).await?;
    assert!(!endpoint_row(first).await?.enabled);
    assert_eq!(mail.queued::<WebhookDisabled>().len(), 1);
    let rows = webhook_lifecycle_rows().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0],
        LifecycleRow {
            scope_type: "team".to_owned(),
            scope_id: acme.id,
            kind: "webhook_disabled".to_owned(),
            period: today.clone(),
        }
    );

    let second = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/second", true).await?;
    fail_three_times(&app, &ada, &acme, second).await?;
    assert!(!endpoint_row(second).await?.enabled);
    assert_eq!(
        mail.queued::<WebhookDisabled>().len(),
        1,
        "the second endpoint on the same day sent another email"
    );
    assert_eq!(webhook_lifecycle_rows().await?.len(), 1);

    app.travel(1.days());
    let next_day = laravel::now().format("%Y-%m-%d").to_string();
    assert_ne!(next_day, today);
    let third = create_endpoint(&app, &ada, &acme, "https://93.184.216.34/third", true).await?;
    fail_three_times(&app, &ada, &acme, third).await?;
    assert!(!endpoint_row(third).await?.enabled);
    assert_eq!(mail.queued::<WebhookDisabled>().len(), 2);
    let rows = webhook_lifecycle_rows().await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].period, next_day);
    assert_eq!(rows[1].scope_type, "team");
    assert_eq!(rows[1].scope_id, acme.id);
    assert_eq!(rows[1].kind, "webhook_disabled");

    Ok(())
}

#[laravel::test]
async fn a_success_resets_the_failure_count_before_the_threshold(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let endpoint = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    let mail = mail::fake();

    let failing = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
    let http = client::fake().with("*", 500);
    app.job(DeliverWebhook { delivery_id: failing })
        .attempt(1)
        .await
        .assert_released_after(10.seconds());
    app.job(DeliverWebhook { delivery_id: failing })
        .attempt(2)
        .await
        .assert_released_after(60.seconds());
    assert_eq!(endpoint_row(endpoint).await?.failure_count, 2);
    drop(http);

    let succeeding = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
    let http = client::fake().with("*", 200);
    app.job(DeliverWebhook {
        delivery_id: succeeding,
    })
    .attempt(1)
    .await
    .assert_succeeded();
    assert_eq!(endpoint_row(endpoint).await?.failure_count, 0);
    drop(http);

    let later = queue_test_delivery(&app, &ada, &acme, endpoint).await?;
    let _http = client::fake().with("*", 500);
    app.job(DeliverWebhook { delivery_id: later })
        .attempt(1)
        .await
        .assert_released_after(10.seconds());
    let row_endpoint = endpoint_row(endpoint).await?;
    assert_eq!(row_endpoint.failure_count, 1);
    assert!(row_endpoint.enabled);
    assert_eq!(latest_delivery(endpoint).await?.status, "failed");
    mail.assert_not_sent::<WebhookDisabled>();

    Ok(())
}

#[laravel::test]
async fn manual_disable_sends_no_email_and_reenable_resets_failures(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let endpoint = create_endpoint(&app, &ada, &acme, SUBSCRIBED_URL, true).await?;
    set_failure_count(endpoint, 2).await?;
    let mail = mail::fake();

    app.post(endpoint_path(&acme, endpoint))
        .acting_as(&ada)
        .form([("url", SUBSCRIBED_URL), ("events[]", "member.removed")])
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "The webhook endpoint has been saved.");
    let disabled = endpoint_row(endpoint).await?;
    assert!(!disabled.enabled);
    assert_eq!(disabled.failure_count, 2);
    mail.assert_not_sent::<WebhookDisabled>();

    app.post(endpoint_path(&acme, endpoint))
        .acting_as(&ada)
        .form([
            ("url", SUBSCRIBED_URL),
            ("events[]", "member.removed"),
            ("enabled", "1"),
        ])
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "The webhook endpoint has been saved.");
    let enabled = endpoint_row(endpoint).await?;
    assert!(enabled.enabled);
    assert_eq!(enabled.failure_count, 0);
    mail.assert_not_sent::<WebhookDisabled>();

    let http = client::fake().with("*", 500);
    app.post(test_path(&acme, endpoint))
        .acting_as(&ada)
        .await
        .assert_redirect_to(webhooks_path(&acme))
        .assert_session_has("status", "A test webhook has been queued.");
    http.assert_sent_count(1);
    let endpoint = endpoint_row(endpoint).await?;
    assert_eq!(endpoint.failure_count, 1);
    assert!(endpoint.enabled);
    let delivery = latest_delivery(endpoint_id_by_url(&acme, SUBSCRIBED_URL).await?).await?;
    assert_eq!(delivery.status, "failed");
    assert_eq!(delivery.attempts, 1);
    assert_eq!(delivery.response_status, Some(500));
    mail.assert_not_sent::<WebhookDisabled>();

    Ok(())
}
