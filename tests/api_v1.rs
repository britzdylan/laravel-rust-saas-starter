use app::actions::api_keys;
use app::http::handlers::team_settings;
use app::http::middleware::api_key;
use app::models::{ApiKey, ApiKeyScope, Team, User};
use app::routes::api_v1;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::Json;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

const TEAM_URL: &str = "/api/v1/team";
const ECHO_URL: &str = "/api/v1/test/echo";

async fn echo() -> Json<Value> {
    Json(json!({ "ok": true }))
}

/// The production app plus a write-only POST route in the v1 group, so a test can check a
/// confirmed POST without cookies or a CSRF token.
fn with_v1_post() -> Application {
    app::testing::configure()
        .with_routing(|routing, _| {
            routing.routes(|route| {
                api_v1::group(route, |route| {
                    route
                        .post("/test/echo", echo)
                        .middleware(api_key::requires(ApiKeyScope::Write));
                });
            });
        })
        .create()
}

struct TestKey {
    id: u64,
    plain: String,
}

impl TestKey {
    fn bearer(&self) -> String {
        format!("Bearer {}", self.plain)
    }
}

async fn make_key(team: &Team, user: &User, name: &str, scopes: &[ApiKeyScope]) -> laravel::Result<TestKey> {
    let new = api_keys::new_key().await?;
    let scopes = scopes.to_vec();
    let key = create!(ApiKey {
        team_id: team.id,
        created_by: user.id,
        name: name,
        key_hash: &new.key_hash,
        scopes: &scopes,
        last_used_at: None::<Timestamp>,
    })
    .await?;

    Ok(TestKey {
        id: key.id,
        plain: new.plain_text,
    })
}

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .email("ada@example.com")
                .password("Secret123")
        })
        .create()
        .await
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct KeyRow {
    id: u64,
    key_hash: String,
    last_used_at: Option<Timestamp>,
}

async fn key_row(id: u64) -> laravel::Result<KeyRow> {
    db::query!("SELECT id, key_hash, last_used_at FROM api_keys WHERE id = {id}")
        .select_as::<KeyRow>()
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| laravel::Error::msg("the API key row is missing"))
}

fn assert_team_body(response: &TestResponse, team: &Team) {
    response
        .assert_ok()
        .assert_header_contains("content-type", "application/json")
        .assert_header("x-ratelimit-limit", "60")
        .assert_header_missing("set-cookie")
        .assert_exact_json(json!({
            "success": true,
            "message": "M_TEAM",
            "data": { "id": team.id, "name": &team.name, "personal": team.personal },
        }));
}

fn assert_unauthenticated(response: &TestResponse) {
    response
        .assert_unauthorized()
        .assert_header("www-authenticate", "Bearer")
        .assert_header_missing("set-cookie")
        .assert_json_missing_path("data")
        .assert_exact_json(json!({
            "success": false,
            "message": "E_UNAUTHENTICATED",
            "status": 401,
        }));
}

fn assert_scope_missing(response: &TestResponse) {
    response
        .assert_forbidden()
        .assert_header_missing("www-authenticate")
        .assert_json_missing_path("data")
        .assert_exact_json(json!({
            "success": false,
            "message": "E_API_KEY_SCOPE_MISSING",
            "status": 403,
        }));
}

async fn assert_no_plain_key_in_a_column(plain: &str) -> laravel::Result<()> {
    let found: i64 = db::query!(
        "SELECT COUNT(*) FROM api_keys WHERE \
         id::text = {plain} OR team_id::text = {plain} OR created_by::text = {plain} OR \
         name = {plain} OR key_hash = {plain} OR scopes::text = {plain} OR \
         last_used_at::text = {plain} OR created_at::text = {plain} OR updated_at::text = {plain}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    assert_eq!(found, 0, "the plain key is not in any column");

    Ok(())
}

#[laravel::test]
async fn the_team_route_returns_the_team_of_the_key(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let key = make_key(&acme, &ada, "CI", &[ApiKeyScope::Read]).await?;

    let response = app.get(TEAM_URL).header("authorization", key.bearer()).await;
    assert_team_body(&response, &acme);

    let row = key_row(key.id).await?;
    assert!(row.last_used_at.is_some(), "last_used_at is set after a use");

    Ok(())
}

#[laravel::test]
async fn the_team_comes_from_the_key_not_from_the_creators_current_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let beta = Team::factory().named("Beta").owner(&ada).create().await?;
    let mut ada_row = User::find_or_fail(ada.id).await?;
    update!(ada_row {
        current_team_id: Some(beta.id)
    })
    .await?;
    let acme_key = make_key(&acme, &ada, "Acme key", &[ApiKeyScope::Read]).await?;
    let beta_key = make_key(&beta, &ada, "Beta key", &[ApiKeyScope::Read]).await?;

    let acme_response = app.get(TEAM_URL).header("authorization", acme_key.bearer()).await;
    assert_team_body(&acme_response, &acme);
    let body = acme_response.text();
    assert!(!body.contains("Beta"), "the Acme key body has no `Beta`: {body}");
    assert!(
        !body.contains(&beta.id.to_string()),
        "the Acme key body has no Beta id: {body}"
    );

    let beta_response = app.get(TEAM_URL).header("authorization", beta_key.bearer()).await;
    assert_team_body(&beta_response, &beta);

    let query_response = app
        .get(format!("{TEAM_URL}?team={}&team_id={}", beta.id, beta.id))
        .header("authorization", acme_key.bearer())
        .await;
    assert_team_body(&query_response, &acme);

    Ok(())
}

#[laravel::test]
async fn a_key_created_in_team_settings_authenticates(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let settings_url = format!("/teams/{}/settings", acme.id);
    let api_keys_url = format!("/teams/{}/api-keys", acme.id);

    let created = app
        .post(&api_keys_url)
        .acting_as(&ada)
        .from(&settings_url)
        .form([("name", "CI"), ("scopes[]", "read")])
        .await;
    created.assert_redirect_to_route(team_settings::edit, &acme);

    let page = app.get(&settings_url).acting_as(&ada).with_cookies_from(&created).await;
    page.assert_ok();
    let plain = page
        .assert_inertia()
        .page()
        .flash
        .get("api_key")
        .and_then(Value::as_str)
        .expect("the page after creation flashes the plain API key")
        .to_owned();

    let response = app
        .get(TEAM_URL)
        .header("authorization", format!("Bearer {plain}"))
        .await;
    assert_team_body(&response, &acme);

    let key_hash = api_keys::hash_key(&plain);
    let team_id = acme.id;
    let row: KeyRow = db::query!("SELECT id, key_hash, last_used_at FROM api_keys WHERE team_id = {team_id}")
        .select_as::<KeyRow>()
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| laravel::Error::msg("the API key row is missing"))?;
    assert_eq!(row.key_hash, key_hash);
    assert!(row.last_used_at.is_some(), "last_used_at is set after a use");

    Ok(())
}

#[laravel::test]
async fn a_missing_or_unknown_key_gets_a_bearer_challenge(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let key = make_key(&acme, &ada, "CI", &[ApiKeyScope::Read]).await?;

    let headers = [None, Some("Basic abc"), Some("Bearer"), Some("Bearer not-a-key")];
    for header in headers {
        let response = match header {
            Some(value) => app.get(TEAM_URL).header("authorization", value).await,
            None => app.get(TEAM_URL).await,
        };
        assert_unauthenticated(&response);
    }

    let row = key_row(key.id).await?;
    assert_eq!(row.last_used_at, None, "a 401 does not change last_used_at");

    Ok(())
}

#[laravel::test]
async fn a_revoked_key_is_rejected_at_once(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let key = make_key(&acme, &ada, "CI", &[ApiKeyScope::Read]).await?;

    let first = app.get(TEAM_URL).header("authorization", key.bearer()).await;
    assert_team_body(&first, &acme);

    let revoked = app
        .delete(format!("/teams/{}/api-keys/{}", acme.id, key.id))
        .acting_as(&ada)
        .await;
    revoked.assert_redirect();

    let after = app.get(TEAM_URL).header("authorization", key.bearer()).await;
    assert_unauthenticated(&after);

    assert_no_plain_key_in_a_column(&key.plain).await?;

    Ok(())
}

#[laravel::test]
async fn a_session_cookie_alone_gives_no_access(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;

    let session = app
        .post("/login")
        .form([("email", ada.email.as_str()), ("password", "Secret123")])
        .await;
    session.assert_redirect();

    let with_cookie = app.get(TEAM_URL).with_cookies_from(&session).await;
    assert_unauthenticated(&with_cookie);

    let guest = app.get(TEAM_URL).await;
    assert_unauthenticated(&guest);

    Ok(())
}

#[laravel::test(app = with_v1_post)]
async fn a_session_cookie_alone_gives_no_access_to_a_post(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;

    let session = app
        .post("/login")
        .form([("email", ada.email.as_str()), ("password", "Secret123")])
        .await;
    session.assert_redirect();

    let response = app
        .post(ECHO_URL)
        .header("sec-fetch-site", "cross-site")
        .with_cookies_from(&session)
        .json(json!({ "name": "x" }))
        .await;
    assert_unauthenticated(&response);

    Ok(())
}

#[laravel::test]
async fn a_key_with_the_read_scope_reads_the_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let cases: [&[ApiKeyScope]; 2] = [&[ApiKeyScope::Read], &[ApiKeyScope::Read, ApiKeyScope::Write]];
    for (index, scopes) in cases.into_iter().enumerate() {
        let key = make_key(&acme, &ada, &format!("Key {index}"), scopes).await?;
        let response = app.get(TEAM_URL).header("authorization", key.bearer()).await;
        assert_team_body(&response, &acme);
    }

    Ok(())
}

#[laravel::test(app = with_v1_post)]
async fn a_key_with_the_write_scope_posts(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let cases: [&[ApiKeyScope]; 2] = [&[ApiKeyScope::Write], &[ApiKeyScope::Read, ApiKeyScope::Write]];
    for (index, scopes) in cases.into_iter().enumerate() {
        let key = make_key(&acme, &ada, &format!("Key {index}"), scopes).await?;
        let response = app
            .post(ECHO_URL)
            .header("authorization", key.bearer())
            .header("content-type", "application/json")
            .json(json!({ "name": "x" }))
            .await;
        response.assert_ok().assert_exact_json(json!({ "ok": true }));
    }

    Ok(())
}

#[laravel::test]
async fn a_key_without_the_read_scope_cannot_read_the_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let key = make_key(&acme, &ada, "Writer", &[ApiKeyScope::Write]).await?;

    let response = app.get(TEAM_URL).header("authorization", key.bearer()).await;
    assert_scope_missing(&response);
    let body = response.text();
    assert!(!body.contains("Acme"), "a 403 has no team name: {body}");

    let row = key_row(key.id).await?;
    assert!(row.last_used_at.is_some(), "the guard ran before the scope check");

    Ok(())
}

#[laravel::test(app = with_v1_post)]
async fn a_key_without_the_write_scope_cannot_post(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let key = make_key(&acme, &ada, "Reader", &[ApiKeyScope::Read]).await?;

    let response = app
        .post(ECHO_URL)
        .header("authorization", key.bearer())
        .header("content-type", "application/json")
        .json(json!({ "name": "x" }))
        .await;
    assert_scope_missing(&response);
    assert_ne!(response.json(), json!({ "ok": true }), "the handler does not run");

    Ok(())
}

#[laravel::test(app = with_v1_post)]
async fn a_post_route_in_the_v1_group_accepts_a_key_without_a_cookie_or_csrf_token(
    app: Application,
) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let key = make_key(&acme, &ada, "Writer", &[ApiKeyScope::Write]).await?;

    let response = app
        .post(ECHO_URL)
        .header("authorization", key.bearer())
        .header("content-type", "application/json")
        .json(json!({ "name": "x" }))
        .await;
    response
        .assert_ok()
        .assert_header_missing("set-cookie")
        .assert_header("x-ratelimit-limit", "60")
        .assert_exact_json(json!({ "ok": true }));

    let row = key_row(key.id).await?;
    assert!(row.last_used_at.is_some(), "last_used_at is set after a use");

    Ok(())
}

#[laravel::test]
async fn a_key_is_limited_to_sixty_requests_a_minute(app: Application) -> laravel::Result<()> {
    // The limit refills bit by bit as time passes, so the burst must not cross a refill.
    app.freeze_time();

    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let key_a = make_key(&acme, &ada, "A", &[ApiKeyScope::Read]).await?;
    let key_b = make_key(&acme, &ada, "B", &[ApiKeyScope::Read]).await?;

    for _ in 0..60 {
        app.get(TEAM_URL)
            .header("authorization", key_a.bearer())
            .await
            .assert_ok();
    }

    app.get(TEAM_URL)
        .header("authorization", key_a.bearer())
        .await
        .assert_status(429)
        .assert_header_present("retry-after")
        .assert_exact_json(json!({
            "success": false,
            "message": "E_TOO_MANY_REQUESTS",
            "status": 429,
        }));

    app.get(TEAM_URL)
        .header("authorization", key_b.bearer())
        .await
        .assert_ok();

    app.travel(1.minutes());

    app.get(TEAM_URL)
        .header("authorization", key_a.bearer())
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn last_used_at_updates_at_most_once_a_minute(app: Application) -> laravel::Result<()> {
    app.freeze_second();

    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let key_a = make_key(&acme, &ada, "A", &[ApiKeyScope::Read]).await?;
    let key_b = make_key(&acme, &ada, "B", &[ApiKeyScope::Read]).await?;

    let first = laravel::now().timestamp();
    app.get(TEAM_URL)
        .header("authorization", key_a.bearer())
        .await
        .assert_ok();
    assert_eq!(key_row(key_a.id).await?.last_used_at, Some(first));
    assert_eq!(key_row(key_b.id).await?.last_used_at, None);

    app.travel(30.seconds());
    app.get(TEAM_URL)
        .header("authorization", key_a.bearer())
        .await
        .assert_ok();
    assert_eq!(key_row(key_a.id).await?.last_used_at, Some(first));

    app.travel(31.seconds());
    app.get(TEAM_URL)
        .header("authorization", key_a.bearer())
        .await
        .assert_ok();
    let second = laravel::now().timestamp();
    assert_ne!(second, first);
    assert_eq!(key_row(key_a.id).await?.last_used_at, Some(second));
    assert_eq!(key_row(key_b.id).await?.last_used_at, None);

    app.travel(61.seconds());
    let bad = app.get(TEAM_URL).header("authorization", "Bearer not-a-key").await;
    assert_unauthenticated(&bad);
    assert_eq!(key_row(key_a.id).await?.last_used_at, Some(second));

    app.get(TEAM_URL)
        .header("authorization", key_a.bearer())
        .await
        .assert_ok();
    assert_eq!(key_row(key_a.id).await?.last_used_at, Some(laravel::now().timestamp()));

    Ok(())
}
