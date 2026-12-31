use app::http::handlers::{team_members, team_settings};
use app::lang::date;
use app::models::{Team, User};
use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn sha256_hex(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());

    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn timestamp(text: &str) -> Timestamp {
    text.parse().expect("a valid timestamp")
}

fn settings_url(team: &Team) -> String {
    format!("/teams/{}/settings", team.id)
}

fn api_keys_url(team: &Team) -> String {
    format!("/teams/{}/api-keys", team.id)
}

fn api_key_url(team: &Team, id: u64) -> String {
    format!("/teams/{}/api-keys/{}", team.id, id)
}

fn member_url(team: &Team, user: &User) -> String {
    format!("/teams/{}/members/{}", team.id, user.id)
}

fn membership_url(team: &Team) -> String {
    format!("/teams/{}/membership", team.id)
}

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").email("ada@example.com"))
        .create()
        .await
}

async fn grace() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Grace").last_name("Hopper").email("grace@example.com"))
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

fn assert_forbidden(response: &TestResponse) {
    response
        .assert_forbidden()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 403);
}

fn assert_not_found(response: &TestResponse) {
    response
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct ApiKeyRow {
    id: u64,
    team_id: u64,
    created_by: u64,
    name: String,
    key_hash: String,
    scopes: Value,
    last_used_at: Option<Timestamp>,
    created_at: Timestamp,
}

#[derive(Debug)]
struct SeededKey {
    id: u64,
    key_hash: String,
}

async fn insert_key(
    team_id: u64,
    created_by: u64,
    name: &str,
    scopes: &[&str],
    created_at: &str,
    last_used_at: Option<&str>,
) -> laravel::Result<SeededKey> {
    let key_hash = sha256_hex(&format!("seed:{team_id}:{created_at}:{name}"));
    let scopes = json!(scopes);
    let id = db::query!(
        "INSERT INTO api_keys \
         (team_id, created_by, name, key_hash, scopes, last_used_at, created_at, updated_at) \
         VALUES ({team_id}, {created_by}, {name}, {key_hash}, {scopes}, \
                 {last_used_at}::timestamp, {created_at}::timestamp, {created_at}::timestamp) \
         RETURNING id"
    )
    .scalar::<u64>()
    .await?
    .expect("the inserted API key has an id");

    Ok(SeededKey { id, key_hash })
}

async fn api_keys_of(team_id: u64) -> laravel::Result<Vec<ApiKeyRow>> {
    db::query!(
        "SELECT id, team_id, created_by, name, key_hash, scopes, last_used_at, created_at \
         FROM api_keys WHERE team_id = {team_id} ORDER BY id DESC"
    )
    .select_as::<ApiKeyRow>()
    .await
}

async fn api_key_count(team_id: u64) -> laravel::Result<i64> {
    Ok(db::query!("SELECT COUNT(*) FROM api_keys WHERE team_id = {team_id}")
        .scalar::<i64>()
        .await?
        .unwrap_or(0))
}

async fn post_key(app: &Application, user: &User, team: &Team, fields: Vec<(&str, &str)>) -> TestResponse {
    app.post(api_keys_url(team))
        .acting_as(user)
        .from(&settings_url(team))
        .form(fields)
        .await
}

async fn settings_page(app: &Application, user: &User, team: &Team, after: &TestResponse) -> TestResponse {
    app.get(settings_url(team))
        .acting_as(user)
        .with_cookies_from(after)
        .await
}

fn key_json(id: u64, name: &str, scopes: &[&str], created_at: Timestamp, last_used_at: Option<Timestamp>) -> Value {
    json!({
        "id": id,
        "name": name,
        "scopes": scopes,
        "created_at": date(created_at),
        "last_used_at": last_used_at.map(date),
    })
}

#[laravel::test]
async fn an_owner_opens_team_settings_with_no_api_keys(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let page = app.get(settings_url(&acme)).acting_as(&ada).await;
    page.assert_ok();
    let inertia = page.assert_inertia();
    inertia.component("teams/Settings").equals("api_keys", json!([]));
    assert_only_page_props(&inertia, &["api_keys", "invitations"]);

    Ok(())
}

#[laravel::test]
async fn an_owner_creates_an_api_key_and_sees_it_one_time_only(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let created = post_key(
        &app,
        &ada,
        &acme,
        vec![("name", "CI"), ("scopes[]", "read"), ("scopes[]", "write")],
    )
    .await;
    created
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The API key has been created.");

    let first = settings_page(&app, &ada, &acme, &created).await;
    first.assert_ok();
    let page = first.assert_inertia();
    page.component("teams/Settings");

    let plain = page
        .page()
        .flash
        .get("api_key")
        .and_then(Value::as_str)
        .expect("the page after creation flashes the plain API key")
        .to_owned();
    assert!(plain.starts_with("sk_"), "the plain key starts with sk_: {plain}");
    let secret = &plain[3..];
    assert_eq!(secret.len(), 64, "the plain key has 64 random characters: {plain}");
    assert!(
        secret.chars().all(|c| c.is_ascii_alphanumeric()),
        "the plain key has only letters and digits: {plain}"
    );

    let rows = api_keys_of(acme.id).await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.team_id, acme.id);
    assert_eq!(row.created_by, ada.id);
    assert_eq!(row.name, "CI");
    assert_eq!(row.scopes, json!(["read", "write"]));
    assert_eq!(row.last_used_at, None);
    assert_eq!(row.key_hash, sha256_hex(&plain));
    assert_eq!(row.key_hash.len(), 64);

    let plain_in_a_column: i64 = db::query!(
        "SELECT COUNT(*) FROM api_keys WHERE \
         id::text = {plain} OR team_id::text = {plain} OR created_by::text = {plain} OR \
         name = {plain} OR key_hash = {plain} OR scopes::text = {plain} OR \
         last_used_at::text = {plain} OR created_at::text = {plain} OR updated_at::text = {plain}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    assert_eq!(plain_in_a_column, 0, "the plain key is not in any column");

    page.equals(
        "api_keys",
        json!([key_json(row.id, "CI", &["read", "write"], row.created_at, None)]),
    );
    page.missing("api_keys.0.key_hash");
    page.missing("api_keys.0.created_by");

    let reload = settings_page(&app, &ada, &acme, &first).await;
    reload.assert_ok();
    reload.assert_dont_see(&plain);
    let page = reload.assert_inertia();
    page.missing_flash("api_key").equals(
        "api_keys",
        json!([key_json(row.id, "CI", &["read", "write"], row.created_at, None)]),
    );

    Ok(())
}

#[laravel::test]
async fn an_owner_creates_a_read_only_api_key(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let created = post_key(&app, &ada, &acme, vec![("name", "Read only"), ("scopes[]", "read")]).await;
    created
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The API key has been created.");

    let page = settings_page(&app, &ada, &acme, &created).await;
    page.assert_ok();
    let inertia = page.assert_inertia();
    let plain = inertia
        .page()
        .flash
        .get("api_key")
        .and_then(Value::as_str)
        .expect("the page after creation flashes the plain API key")
        .to_owned();
    assert!(plain.starts_with("sk_"));

    let rows = api_keys_of(acme.id).await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.name, "Read only");
    assert_eq!(row.scopes, json!(["read"]));

    inertia.equals(
        "api_keys",
        json!([key_json(row.id, "Read only", &["read"], row.created_at, None)]),
    );

    Ok(())
}

#[laravel::test]
async fn an_owner_can_have_ten_api_keys(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    for index in 0..9 {
        insert_key(
            acme.id,
            ada.id,
            &format!("Key {index}"),
            &["read"],
            "2026-01-01 10:00:00",
            None,
        )
        .await?;
    }

    let created = post_key(&app, &ada, &acme, vec![("name", "Tenth"), ("scopes[]", "read")]).await;
    created
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The API key has been created.");

    assert_eq!(api_key_count(acme.id).await?, 10);
    let rows = api_keys_of(acme.id).await?;
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[0].name, "Tenth");

    Ok(())
}

#[laravel::test]
async fn extra_fields_on_api_key_create_are_ignored(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let other = grace().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let other_team = Team::factory().named("Beta").owner(&other).create().await?;
    let other_team_id = other_team.id.to_string();
    let other_user_id = other.id.to_string();

    let created = post_key(
        &app,
        &ada,
        &acme,
        vec![
            ("name", "CI"),
            ("scopes[]", "write"),
            ("team_id", &other_team_id),
            ("created_by", &other_user_id),
            ("key_hash", "deadbeef"),
            ("last_used_at", "2020-01-01"),
            ("id", "999999"),
        ],
    )
    .await;
    created
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The API key has been created.");

    let page = settings_page(&app, &ada, &acme, &created).await;
    page.assert_ok();
    let plain = page
        .assert_inertia()
        .page()
        .flash
        .get("api_key")
        .and_then(Value::as_str)
        .expect("the page after creation flashes the plain API key")
        .to_owned();

    let rows = api_keys_of(acme.id).await?;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.team_id, acme.id);
    assert_eq!(row.created_by, ada.id);
    assert_eq!(row.name, "CI");
    assert_eq!(row.scopes, json!(["write"]));
    assert_eq!(row.last_used_at, None);
    assert_ne!(row.key_hash, "deadbeef");
    assert_eq!(row.key_hash.len(), 64);
    assert_eq!(row.key_hash, sha256_hex(&plain));
    assert_eq!(api_key_count(other_team.id).await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_api_key_name_is_validated(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let long = "a".repeat(256);
    let cases = [
        ("", "The name field is required."),
        (long.as_str(), "The name field must not be greater than 255 characters."),
    ];

    for (name, message) in cases {
        let response = post_key(&app, &ada, &acme, vec![("name", name), ("scopes[]", "read")]).await;
        response
            .assert_redirect_to_route(team_settings::edit, &acme)
            .assert_invalid(&["name"])
            .assert_invalid_messages(&[("name", message)])
            .assert_session_missing("status");

        let page = settings_page(&app, &ada, &acme, &response).await;
        page.assert_inertia().missing_flash("api_key");

        assert_eq!(api_key_count(acme.id).await?, 0);
    }

    Ok(())
}

#[laravel::test]
async fn an_api_key_needs_valid_scopes(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let empty = vec![("name", "CI")];
    let admin_only = vec![("name", "CI"), ("scopes[]", "admin")];
    let read_and_admin = vec![("name", "CI"), ("scopes[]", "read"), ("scopes[]", "admin")];
    let cases: [(Vec<(&str, &str)>, &str); 3] = [
        (empty, "Choose at least one scope."),
        (admin_only, "Choose only the read and write scopes."),
        (read_and_admin, "Choose only the read and write scopes."),
    ];

    for (fields, message) in cases {
        let response = post_key(&app, &ada, &acme, fields).await;
        response
            .assert_redirect_to_route(team_settings::edit, &acme)
            .assert_invalid(&["scopes"])
            .assert_invalid_messages(&[("scopes", message)])
            .assert_session_missing("status");

        let page = settings_page(&app, &ada, &acme, &response).await;
        page.assert_inertia().missing_flash("api_key");

        assert_eq!(api_key_count(acme.id).await?, 0);
    }

    Ok(())
}

#[laravel::test]
async fn a_team_cannot_have_more_than_ten_api_keys(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    for index in 0..10 {
        insert_key(
            acme.id,
            ada.id,
            &format!("Key {index}"),
            &["read"],
            "2026-01-01 10:00:00",
            None,
        )
        .await?;
    }

    let response = post_key(&app, &ada, &acme, vec![("name", "Eleventh"), ("scopes[]", "read")]).await;
    response
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_invalid(&["name"])
        .assert_invalid_messages(&[("name", "You can have at most 10 API keys per team.")])
        .assert_session_missing("status");

    let page = settings_page(&app, &ada, &acme, &response).await;
    page.assert_inertia().missing_flash("api_key");
    assert_eq!(api_key_count(acme.id).await?, 10);

    Ok(())
}

#[laravel::test]
async fn a_member_an_outsider_a_guest_or_an_unverified_user_cannot_create_api_keys(
    app: Application,
) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let unverified = User::factory().unverified().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    assert_forbidden(&app.get(settings_url(&acme)).acting_as(&grace).await);
    let response = post_key(&app, &grace, &acme, vec![("name", "CI"), ("scopes[]", "read")]).await;
    assert_forbidden(&response);

    assert_not_found(&app.get(settings_url(&acme)).acting_as(&outsider).await);
    let response = post_key(&app, &outsider, &acme, vec![("name", "CI"), ("scopes[]", "read")]).await;
    assert_not_found(&response);

    app.get(settings_url(&acme)).await.assert_redirect_to("/login");
    app.post(api_keys_url(&acme))
        .form([("name", "CI"), ("scopes[]", "read")])
        .await
        .assert_redirect_to("/login");

    app.get(settings_url(&acme))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    app.post(api_keys_url(&acme))
        .acting_as(&unverified)
        .form([("name", "CI"), ("scopes[]", "read")])
        .await
        .assert_redirect_to("/verify-email");

    assert_eq!(api_key_count(acme.id).await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_owner_lists_the_api_keys_of_the_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let beta = Team::factory().named("Beta").owner(&grace).create().await?;

    let first = insert_key(acme.id, ada.id, "First", &["read"], "2026-01-01 10:00:00", None).await?;
    let second = insert_key(
        acme.id,
        grace.id,
        "Second",
        &["read", "write"],
        "2026-01-02 10:00:00",
        Some("2026-01-05 10:00:00"),
    )
    .await?;
    let never_used = insert_key(acme.id, ada.id, "Never used", &["read"], "2026-01-03 10:00:00", None).await?;
    let used = insert_key(
        acme.id,
        grace.id,
        "Used",
        &["read", "write"],
        "2026-01-04 10:00:00",
        Some("2026-01-06 10:00:00"),
    )
    .await?;
    insert_key(beta.id, grace.id, "Other team", &["read"], "2026-01-07 10:00:00", None).await?;

    let page = app.get(settings_url(&acme)).acting_as(&ada).await;
    page.assert_ok();
    page.assert_dont_see("Other team");
    let inertia = page.assert_inertia();
    inertia.component("teams/Settings").equals(
        "api_keys",
        json!([
            key_json(
                used.id,
                "Used",
                &["read", "write"],
                timestamp("2026-01-04T10:00:00Z"),
                Some(timestamp("2026-01-06T10:00:00Z")),
            ),
            key_json(
                never_used.id,
                "Never used",
                &["read"],
                timestamp("2026-01-03T10:00:00Z"),
                None,
            ),
            key_json(
                second.id,
                "Second",
                &["read", "write"],
                timestamp("2026-01-02T10:00:00Z"),
                Some(timestamp("2026-01-05T10:00:00Z")),
            ),
            key_json(first.id, "First", &["read"], timestamp("2026-01-01T10:00:00Z"), None,),
        ]),
    );
    for index in 0..4 {
        inertia.missing(&format!("api_keys.{index}.key_hash"));
        inertia.missing(&format!("api_keys.{index}.created_by"));
    }

    Ok(())
}

#[laravel::test]
async fn an_owner_revokes_an_api_key(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let key = insert_key(acme.id, ada.id, "CI", &["read"], "2026-01-01 10:00:00", None).await?;
    let keep = insert_key(acme.id, ada.id, "Keep", &["read", "write"], "2026-01-02 10:00:00", None).await?;

    let response = app.delete(api_key_url(&acme, key.id)).acting_as(&ada).await;
    response
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The API key has been revoked.");

    let rows = api_keys_of(acme.id).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, keep.id);
    assert_eq!(rows[0].name, "Keep");

    let page = settings_page(&app, &ada, &acme, &response).await;
    page.assert_ok();
    let inertia = page.assert_inertia();
    inertia.missing_flash("api_key").equals(
        "api_keys",
        json!([key_json(
            keep.id,
            "Keep",
            &["read", "write"],
            timestamp("2026-01-02T10:00:00Z"),
            None,
        )]),
    );

    Ok(())
}

#[laravel::test]
async fn a_member_an_outsider_a_guest_or_an_unverified_user_cannot_revoke_an_api_key(
    app: Application,
) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let unverified = User::factory().unverified().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let key = insert_key(acme.id, ada.id, "CI", &["read"], "2026-01-01 10:00:00", None).await?;
    let url = api_key_url(&acme, key.id);

    assert_forbidden(&app.delete(&url).acting_as(&grace).await);
    assert_not_found(&app.delete(&url).acting_as(&outsider).await);
    app.delete(&url).await.assert_redirect_to("/login");
    app.delete(&url)
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");

    assert_eq!(api_key_count(acme.id).await?, 1);

    Ok(())
}

#[laravel::test]
async fn an_api_key_of_another_team_or_an_unknown_key_is_not_found(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let beta = Team::factory().named("Beta").owner(&grace).create().await?;
    let beta_key = insert_key(beta.id, grace.id, "Beta key", &["read"], "2026-01-01 10:00:00", None).await?;
    let acme_key = insert_key(acme.id, ada.id, "Acme key", &["read"], "2026-01-01 10:00:00", None).await?;

    assert_not_found(&app.delete(api_key_url(&acme, beta_key.id)).acting_as(&ada).await);
    assert_not_found(&app.delete(api_key_url(&beta, beta_key.id)).acting_as(&ada).await);
    assert_not_found(
        &app.delete(format!("/teams/{}/api-keys/999999999", acme.id))
            .acting_as(&ada)
            .await,
    );
    assert_not_found(
        &app.delete(format!("/teams/{}/api-keys/abc", acme.id))
            .acting_as(&ada)
            .await,
    );

    assert_eq!(api_key_count(beta.id).await?, 1);
    let acme_keys = api_keys_of(acme.id).await?;
    assert_eq!(acme_keys.len(), 1);
    assert_eq!(acme_keys[0].id, acme_key.id);

    Ok(())
}

#[laravel::test]
async fn an_outsider_or_member_does_not_see_the_api_keys_of_a_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = User::factory().create().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    insert_key(acme.id, ada.id, "Acme Secret", &["read"], "2026-01-01 10:00:00", None).await?;

    let response = app.get(settings_url(&acme)).acting_as(&outsider).await;
    assert_not_found(&response);
    response.assert_dont_see("Acme Secret");

    let response = app.get(settings_url(&acme)).acting_as(&grace).await;
    assert_forbidden(&response);
    response.assert_dont_see("Acme Secret");

    Ok(())
}

#[laravel::test]
async fn removing_a_member_revokes_the_keys_they_made_for_the_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory().named("Acme").owner(&ada).owner(&grace).create().await?;
    let beta = Team::factory().named("Beta").owner(&grace).create().await?;
    let ada_key = insert_key(acme.id, ada.id, "Ada CI", &["read"], "2026-01-01 10:00:00", None).await?;
    let grace_key = insert_key(acme.id, grace.id, "Grace CI", &["read"], "2026-01-02 10:00:00", None).await?;
    let other_key = insert_key(beta.id, grace.id, "Other team", &["read"], "2026-01-03 10:00:00", None).await?;

    app.delete(member_url(&acme, &grace))
        .acting_as(&ada)
        .await
        .assert_redirect_to_route(team_members::index, &acme)
        .assert_session_has("status", "The member has been removed.");

    let grace_hash = &grace_key.key_hash;
    let found_by_hash: i64 = db::query!("SELECT COUNT(*) FROM api_keys WHERE key_hash = {grace_hash}")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    assert_eq!(found_by_hash, 0, "the removed member's key is gone");

    let acme_keys = api_keys_of(acme.id).await?;
    assert_eq!(acme_keys.len(), 1);
    assert_eq!(acme_keys[0].id, ada_key.id);
    assert_eq!(api_key_count(beta.id).await?, 1);
    let beta_keys = api_keys_of(beta.id).await?;
    assert_eq!(beta_keys[0].id, other_key.id);

    let page = app.get(settings_url(&acme)).acting_as(&ada).await;
    page.assert_ok();
    page.assert_see("Ada CI");
    page.assert_dont_see("Grace CI");
    let inertia = page.assert_inertia();
    inertia.component("teams/Settings").equals(
        "api_keys",
        json!([key_json(
            ada_key.id,
            "Ada CI",
            &["read"],
            timestamp("2026-01-01T10:00:00Z"),
            None,
        )]),
    );

    Ok(())
}

#[laravel::test]
async fn a_member_who_leaves_revokes_the_keys_they_made_for_the_team(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let grace_id = i64::try_from(grace.id).unwrap();
    let acme_id = i64::try_from(acme.id).unwrap();
    db::query!("UPDATE users SET current_team_id = {acme_id} WHERE id = {grace_id}")
        .statement()
        .await?;

    let _grace_key = insert_key(acme.id, grace.id, "Grace CI", &["read"], "2026-01-01 10:00:00", None).await?;
    let ada_key = insert_key(acme.id, ada.id, "Ada CI", &["read"], "2026-01-02 10:00:00", None).await?;

    app.delete(membership_url(&acme))
        .acting_as(&grace)
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "You left the team.");

    let acme_keys = api_keys_of(acme.id).await?;
    assert_eq!(acme_keys.len(), 1);
    assert_eq!(acme_keys[0].id, ada_key.id);
    assert_eq!(acme_keys[0].name, "Ada CI");

    Ok(())
}

#[laravel::test]
async fn the_last_owner_keeps_their_membership_and_api_keys(app: Application) -> laravel::Result<()> {
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let ada_id = i64::try_from(ada.id).unwrap();
    let acme_id = i64::try_from(acme.id).unwrap();
    db::query!("UPDATE users SET current_team_id = {acme_id} WHERE id = {ada_id}")
        .statement()
        .await?;
    let key = insert_key(acme.id, ada.id, "Ada CI", &["read"], "2026-01-01 10:00:00", None).await?;

    app.delete(member_url(&acme, &ada))
        .acting_as(&ada)
        .await
        .assert_redirect_to_route(team_members::index, &acme)
        .assert_session_has("status", "The last owner cannot be removed.");

    let memberships: i64 =
        db::query!("SELECT COUNT(*) FROM team_user WHERE team_id = {acme_id} AND user_id = {ada_id}")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
    assert_eq!(memberships, 1);
    assert_eq!(api_key_count(acme.id).await?, 1);

    app.delete(membership_url(&acme))
        .acting_as(&ada)
        .await
        .assert_redirect_to_route(team_members::index, &acme)
        .assert_session_has("status", "The last owner cannot leave the team.");

    let memberships: i64 =
        db::query!("SELECT COUNT(*) FROM team_user WHERE team_id = {acme_id} AND user_id = {ada_id}")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
    assert_eq!(memberships, 1);
    let keys = api_keys_of(acme.id).await?;
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].id, key.id);
    assert_eq!(User::find_or_fail(ada.id).await?.current_team_id, Some(acme.id));

    Ok(())
}
