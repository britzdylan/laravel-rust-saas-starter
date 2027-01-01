use std::time::{SystemTime, UNIX_EPOCH};

use app::http::handlers::{dashboard, email_verifications};
use app::models::User;
use laravel::config::Env;
use laravel::db::{self, AssertSqlSafe};
use laravel::testing::prelude::*;

const PASSWORD: &str = "Secret123";
const TEAMS_MIGRATION: &str = "2026_12_30_000003_create_teams_table";
const INVITATIONS_MIGRATION: &str = "2026_12_30_000004_create_invitations_table";
const SUBSCRIPTIONS_MIGRATION: &str = "2026_12_30_000005_create_subscriptions_table";
const API_KEYS_MIGRATION: &str = "2026_12_31_000000_create_api_keys_table";
const WEBHOOKS_MIGRATION: &str = "2026_12_31_000000_create_webhook_tables";
const UPDATE_SUBSCRIPTIONS_MIGRATION: &str = "2027_01_01_000000_update_subscriptions_table";

fn base_database_url() -> String {
    Env::from_process()
        .get::<String>("DATABASE_URL")
        .expect("DATABASE_URL is set in .env or the environment")
}

fn replace_database(url: &str, database: &str) -> String {
    let (before_query, query) = match url.split_once('?') {
        Some((before, query)) => (before, Some(query)),
        None => (url, None),
    };
    let prefix = &before_query[..before_query.rfind('/').expect("the database URL has a path")];

    match query {
        Some(query) => format!("{prefix}/{database}?{query}"),
        None => format!("{prefix}/{database}"),
    }
}

fn unique_database_name(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the system clock is after 1970")
        .as_nanos();

    format!("{prefix}_{}_{nanos}", std::process::id())
}

fn app_for_database(url: &str) -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DATABASE_URL", url),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("MAIL_MAILER", "log"),
        ])
        .create()
}

async fn execute(app: &Application, sql: String) -> laravel::Result<()> {
    app.scope(async move || {
        db::default_connection()?.query(AssertSqlSafe(sql)).statement().await?;

        Ok(())
    })
    .await
}

async fn scalar<T>(app: &Application, sql: String) -> laravel::Result<T>
where
    T: db::Decode + Send + 'static,
{
    app.scope(async move || {
        db::default_connection()?
            .query(AssertSqlSafe(sql))
            .scalar::<T>()
            .await?
            .ok_or_else(|| laravel::Error::msg("query returned no value"))
    })
    .await
}

fn sql_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

async fn create_isolated_database(prefix: &str) -> laravel::Result<(String, Application, Application)> {
    let base = base_database_url();
    let name = unique_database_name(prefix);
    let admin = app_for_database(&replace_database(&base, "postgres"));

    execute(&admin, format!("CREATE DATABASE \"{name}\"")).await?;

    let target = app_for_database(&replace_database(&base, &name));

    Ok((name, admin, target))
}

async fn drop_isolated_database(name: &str, admin: &Application) -> laravel::Result<()> {
    execute(admin, format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)")).await
}

async fn migrate_to_pre_teams_state(target: &Application) -> laravel::Result<()> {
    target.command("migrate --force").await.assert_successful();

    execute(target, "ALTER TABLE users DROP COLUMN current_team_id".to_owned()).await?;
    execute(target, "DROP TABLE subscriptions".to_owned()).await?;
    execute(target, "DROP TABLE webhook_deliveries".to_owned()).await?;
    execute(target, "DROP TABLE webhook_endpoints".to_owned()).await?;
    execute(target, "DROP TABLE invitations".to_owned()).await?;
    execute(target, "DROP TABLE api_keys".to_owned()).await?;
    execute(target, "DROP TABLE team_user".to_owned()).await?;
    execute(target, "DROP TABLE teams".to_owned()).await?;
    execute(
        target,
        format!(
            "DELETE FROM migrations WHERE migration IN ({}, {}, {}, {}, {}, {})",
            sql_literal(TEAMS_MIGRATION),
            sql_literal(INVITATIONS_MIGRATION),
            sql_literal(SUBSCRIPTIONS_MIGRATION),
            sql_literal(API_KEYS_MIGRATION),
            sql_literal(WEBHOOKS_MIGRATION),
            sql_literal(UPDATE_SUBSCRIPTIONS_MIGRATION)
        ),
    )
    .await?;

    assert!(!table_exists(target, "subscriptions").await?);
    assert!(!table_exists(target, "invitations").await?);
    assert!(!table_exists(target, "api_keys").await?);
    assert!(!table_exists(target, "teams").await?);
    assert!(!table_exists(target, "team_user").await?);
    assert!(!table_exists(target, "webhook_endpoints").await?);
    assert!(!column_exists(target, "users", "current_team_id").await?);
    assert!(!teams_migration_recorded(target).await?);

    Ok(())
}

async fn table_exists(app: &Application, table: &str) -> laravel::Result<bool> {
    let count: i64 = scalar(
        app,
        format!(
            "SELECT COUNT(*) FROM information_schema.tables \
             WHERE table_schema = 'public' AND table_name = {}",
            sql_literal(table)
        ),
    )
    .await?;

    Ok(count == 1)
}

async fn column_exists(app: &Application, table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = scalar(
        app,
        format!(
            "SELECT COUNT(*) FROM information_schema.columns \
             WHERE table_schema = 'public' AND table_name = {} AND column_name = {}",
            sql_literal(table),
            sql_literal(column)
        ),
    )
    .await?;

    Ok(count == 1)
}

async fn teams_migration_recorded(app: &Application) -> laravel::Result<bool> {
    let count: i64 = scalar(
        app,
        format!(
            "SELECT COUNT(*) FROM migrations WHERE migration = {}",
            sql_literal(TEAMS_MIGRATION)
        ),
    )
    .await?;

    Ok(count > 0)
}

async fn table_count(app: &Application, table: &str) -> laravel::Result<i64> {
    scalar(app, format!("SELECT COUNT(*) FROM {table}")).await
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct AccountRow {
    id: i64,
    first_name: String,
    last_name: String,
    email: String,
    email_verified_at: Option<String>,
    password: String,
    remember_token: Option<String>,
    pending_email: Option<String>,
    pending_email_token: Option<String>,
    locale: Option<String>,
    avatar_path: Option<String>,
    created_at: String,
    updated_at: String,
}

async fn account(app: &Application, id: i64) -> laravel::Result<AccountRow> {
    app.scope(async move || {
        db::query!(
            "SELECT id, first_name, last_name, email, email_verified_at::text AS email_verified_at, \
             password, remember_token, pending_email, pending_email_token, locale, avatar_path, \
             created_at::text AS created_at, updated_at::text AS updated_at \
             FROM users WHERE id = {id}"
        )
        .select_one_as::<AccountRow>()
        .await?
        .ok_or_else(|| laravel::Error::msg("the account does not exist"))
    })
    .await
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct TeamLink {
    id: i64,
    name: String,
    personal: bool,
    role: String,
}

async fn team_links(app: &Application, user_id: i64) -> laravel::Result<Vec<TeamLink>> {
    app.scope(async move || {
        db::query!(
            "SELECT t.id, t.name, t.personal, tu.role::text AS role \
             FROM teams t JOIN team_user tu ON tu.team_id = t.id \
             WHERE tu.user_id = {user_id} ORDER BY t.id"
        )
        .select_as::<TeamLink>()
        .await
    })
    .await
}

#[derive(db::FromRow)]
struct CurrentTeam {
    current_team_id: Option<i64>,
}

async fn current_team_id(app: &Application, user_id: i64) -> laravel::Result<Option<i64>> {
    app.scope(async move || {
        let row = db::query!("SELECT current_team_id FROM users WHERE id = {user_id}")
            .select_one_as::<CurrentTeam>()
            .await?
            .ok_or_else(|| laravel::Error::msg("the account does not exist"))?;

        Ok(row.current_team_id)
    })
    .await
}

struct ExistingUser<'a> {
    first_name: &'a str,
    last_name: &'a str,
    email: &'a str,
    password_hash: &'a str,
    verified: bool,
    locale: &'a str,
    avatar_path: Option<&'a str>,
    remember_token: &'a str,
    pending_email: Option<&'a str>,
}

async fn insert_existing_user(target: &Application, user: ExistingUser<'_>) -> laravel::Result<i64> {
    let verified_at = if user.verified { "now()" } else { "NULL" };
    let avatar = user.avatar_path.map_or_else(|| "NULL".to_owned(), sql_literal);
    let pending_email = user.pending_email.map_or_else(|| "NULL".to_owned(), sql_literal);

    let sql = format!(
        "INSERT INTO users \
         (first_name, last_name, email, email_verified_at, password, remember_token, pending_email, \
          locale, avatar_path, created_at, updated_at) \
         VALUES ({first}, {last}, {email}, {verified_at}, {password}, {remember}, {pending_email}, \
          {locale}, {avatar}, now(), now()) RETURNING id",
        first = sql_literal(user.first_name),
        last = sql_literal(user.last_name),
        email = sql_literal(user.email),
        password = sql_literal(user.password_hash),
        remember = sql_literal(user.remember_token),
        locale = sql_literal(user.locale),
    );

    scalar(target, sql).await
}

struct Accounts {
    ada_id: i64,
    ada_email: String,
    ada_before: AccountRow,
    grace_id: i64,
    grace_email: String,
    grace_before: AccountRow,
}

async fn insert_ada_and_grace(target: &Application, suffix: &str) -> laravel::Result<Accounts> {
    let password_hash = laravel::hash::make(PASSWORD).await?.into_string();
    let ada_email = format!("ada-{suffix}@example.test");
    let grace_email = format!("grace-{suffix}@example.test");

    let ada_id = insert_existing_user(
        target,
        ExistingUser {
            first_name: "Ada",
            last_name: "Lovelace",
            email: &ada_email,
            password_hash: &password_hash,
            verified: true,
            locale: "fr",
            avatar_path: Some("users/ada/avatar.png"),
            remember_token: "remember-ada",
            pending_email: None,
        },
    )
    .await?;

    let grace_id = insert_existing_user(
        target,
        ExistingUser {
            first_name: "Grace",
            last_name: "Hopper",
            email: &grace_email,
            password_hash: &password_hash,
            verified: false,
            locale: "de",
            avatar_path: None,
            remember_token: "remember-grace",
            pending_email: Some("grace-new@example.test"),
        },
    )
    .await?;

    let ada_before = account(target, ada_id).await?;
    let grace_before = account(target, grace_id).await?;

    Ok(Accounts {
        ada_id,
        ada_email,
        ada_before,
        grace_id,
        grace_email,
        grace_before,
    })
}

async fn assert_migrated(target: &Application, accounts: &Accounts) -> laravel::Result<()> {
    assert_eq!(account(target, accounts.ada_id).await?, accounts.ada_before);
    assert_eq!(account(target, accounts.grace_id).await?, accounts.grace_before);
    assert_eq!(table_count(target, "users").await?, 2);
    assert_eq!(table_count(target, "teams").await?, 2);
    assert_eq!(table_count(target, "team_user").await?, 2);

    let ada_links = team_links(target, accounts.ada_id).await?;
    let grace_links = team_links(target, accounts.grace_id).await?;

    assert_eq!(ada_links.len(), 1);
    assert_eq!(grace_links.len(), 1);

    let ada_team = &ada_links[0];
    let grace_team = &grace_links[0];

    assert_eq!(ada_team.name, "Ada Lovelace");
    assert_eq!(grace_team.name, "Grace Hopper");
    assert!(ada_team.personal);
    assert!(grace_team.personal);
    assert_eq!(ada_team.role, "owner");
    assert_eq!(grace_team.role, "owner");
    assert_ne!(ada_team.id, grace_team.id);
    assert_eq!(current_team_id(target, accounts.ada_id).await?, Some(ada_team.id));
    assert_eq!(current_team_id(target, accounts.grace_id).await?, Some(grace_team.id));

    Ok(())
}

async fn assert_users_can_sign_in(target: &Application, accounts: &Accounts) -> laravel::Result<()> {
    let ada_login = target
        .post("/login")
        .form([("email", accounts.ada_email.as_str()), ("password", PASSWORD)])
        .await;
    ada_login.assert_redirect_to_route(dashboard::show, ());

    target
        .get(&dashboard_of(target, accounts.ada_id).await?)
        .with_cookies_from(&ada_login)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("auth.user.first_name", "Ada")
        .missing("auth.user.current_team_id");

    let grace_login = target
        .post("/login")
        .form([("email", accounts.grace_email.as_str()), ("password", PASSWORD)])
        .await;
    grace_login.assert_redirect_to_route(dashboard::show, ());

    target
        .get("/dashboard")
        .with_cookies_from(&grace_login)
        .await
        .assert_redirect_to_route(email_verifications::create, ());

    Ok(())
}

#[laravel::test]
async fn existing_users_keep_their_accounts_and_get_a_personal_team_on_migrate(
    _app: Application,
) -> laravel::Result<()> {
    let (name, admin, target) = create_isolated_database("laravel_t36_us21").await?;

    let result = async {
        migrate_to_pre_teams_state(&target).await?;
        let accounts = insert_ada_and_grace(&target, &name).await?;

        target.command("migrate --force").await.assert_successful();
        assert_migrated(&target, &accounts).await?;
        let ada_links = team_links(&target, accounts.ada_id).await?;
        let grace_links = team_links(&target, accounts.grace_id).await?;

        target.command("migrate --force").await.assert_successful();
        assert_migrated(&target, &accounts).await?;
        assert_eq!(team_links(&target, accounts.ada_id).await?, ada_links);
        assert_eq!(team_links(&target, accounts.grace_id).await?, grace_links);

        assert_users_can_sign_in(&target, &accounts).await?;
        Ok(())
    }
    .await;

    drop_isolated_database(&name, &admin).await?;
    result
}

#[laravel::test]
async fn the_default_seeder_and_user_factory_create_the_personal_team_graph(app: Application) -> laravel::Result<()> {
    app.seed(app::seeders::database).await;

    let seed_user = User::query()
        .filter(User::email.eq("test@example.com"))
        .first_or_fail()
        .await?;
    let seed_user = User::find_or_fail(seed_user.id).await?;

    let seed_links = team_links(&app, seed_user.id as i64).await?;
    assert_eq!(seed_links.len(), 1);
    assert_eq!(seed_links[0].name, "Test User");
    assert!(seed_links[0].personal);
    assert_eq!(seed_links[0].role, "owner");
    assert_eq!(
        current_team_id(&app, seed_user.id as i64).await?,
        Some(seed_links[0].id)
    );
    assert_eq!(table_count(&app, "teams").await?, 1);
    assert_eq!(table_count(&app, "team_user").await?, 1);

    let factory_user = User::factory().create().await?;
    let factory_user = User::find_or_fail(factory_user.id).await?;

    let factory_links = team_links(&app, factory_user.id as i64).await?;
    assert_eq!(factory_links.len(), 1);
    assert_eq!(
        factory_links[0].name,
        format!("{} {}", factory_user.first_name, factory_user.last_name)
    );
    assert!(factory_links[0].personal);
    assert_eq!(factory_links[0].role, "owner");
    assert_eq!(
        current_team_id(&app, factory_user.id as i64).await?,
        Some(factory_links[0].id)
    );
    assert_eq!(table_count(&app, "teams").await?, 2);
    assert_eq!(table_count(&app, "team_user").await?, 2);

    let team_id = factory_links[0].id;
    let user_id = factory_user.id as i64;
    let duplicate = db::transaction(async |_| {
        db::query!("INSERT INTO team_user (team_id, user_id, role) VALUES ({team_id}, {user_id}, 'member')")
            .insert()
            .await
    })
    .await;
    let error = duplicate.expect_err("a duplicate (team_id, user_id) pair must be rejected");
    assert!(
        db::is_unique_violation(&error),
        "expected a unique violation, got {error:?}"
    );

    assert_eq!(team_links(&app, factory_user.id as i64).await?, factory_links);
    assert_eq!(
        current_team_id(&app, factory_user.id as i64).await?,
        Some(factory_links[0].id)
    );
    assert_eq!(table_count(&app, "team_user").await?, 2);

    Ok(())
}

#[laravel::test]
async fn a_failed_backfill_rolls_back_the_teams_migration_and_can_run_again(_app: Application) -> laravel::Result<()> {
    let (name, admin, target) = create_isolated_database("laravel_t36_us23").await?;

    let result = async {
        migrate_to_pre_teams_state(&target).await?;
        let accounts = insert_ada_and_grace(&target, &name).await?;

        execute(
            &target,
            "CREATE OR REPLACE FUNCTION t36_reject_ada_update() RETURNS trigger AS $$ \
             BEGIN IF OLD.id = TG_ARGV[0]::bigint THEN RAISE EXCEPTION 't36 reject update'; END IF; \
             RETURN NEW; END $$ LANGUAGE plpgsql"
                .to_owned(),
        )
        .await?;
        execute(
            &target,
            format!(
                "CREATE TRIGGER t36_reject_ada_update_trigger BEFORE UPDATE ON users \
                 FOR EACH ROW EXECUTE FUNCTION t36_reject_ada_update({})",
                sql_literal(&accounts.ada_id.to_string())
            ),
        )
        .await?;

        let failed = target.command("migrate --force").await;
        execute(
            &target,
            "DROP TRIGGER IF EXISTS t36_reject_ada_update_trigger ON users".to_owned(),
        )
        .await?;
        execute(&target, "DROP FUNCTION IF EXISTS t36_reject_ada_update()".to_owned()).await?;
        failed.assert_failed();

        assert!(!teams_migration_recorded(&target).await?);
        assert!(!table_exists(&target, "teams").await?);
        assert!(!table_exists(&target, "team_user").await?);
        assert!(!column_exists(&target, "users", "current_team_id").await?);
        assert_eq!(account(&target, accounts.ada_id).await?, accounts.ada_before);
        assert_eq!(account(&target, accounts.grace_id).await?, accounts.grace_before);
        assert_eq!(table_count(&target, "users").await?, 2);

        target.command("migrate --force").await.assert_successful();
        assert_migrated(&target, &accounts).await?;
        target.command("migrate --force").await.assert_successful();
        assert_migrated(&target, &accounts).await?;
        assert_users_can_sign_in(&target, &accounts).await?;

        Ok(())
    }
    .await;

    drop_isolated_database(&name, &admin).await?;
    result
}

/// The dashboard of the current team of the user.
async fn dashboard_of(app: &Application, user_id: i64) -> laravel::Result<String> {
    let team_id = current_team_id(app, user_id)
        .await?
        .ok_or_else(|| laravel::Error::msg("the account does not exist"))?;

    Ok(format!("/teams/{team_id}/dashboard"))
}
