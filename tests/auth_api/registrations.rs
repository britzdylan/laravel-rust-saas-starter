use app::models::User;
use laravel::db::{self, AssertSqlSafe};
use laravel::mail;
use laravel::testing::prelude::*;
use serde_json::Value;

/// The normal database queue, so a rollback can discard a queued mail job.
fn database_queue_app() -> Application {
    app::testing::configure()
        .with_envs([("QUEUE_CONNECTION", "database"), ("MAIL_MAILER", "log")])
        .create()
}

fn registration(email: &str) -> Value {
    json!({
        "first_name": "Ada",
        "last_name": "Lovelace",
        "email": email,
        "password": "Secret123",
        "password_confirmation": "Secret123",
    })
}

#[derive(Debug, PartialEq, db::FromRow)]
struct TeamLink {
    team_id: u64,
    name: String,
    personal: bool,
    role: String,
}

async fn team_links(user_id: u64) -> laravel::Result<Vec<TeamLink>> {
    db::query!(
        "SELECT t.id AS team_id, t.name, t.personal, tu.role::text AS role \
         FROM teams t JOIN team_user tu ON tu.team_id = t.id \
         WHERE tu.user_id = {user_id} ORDER BY t.id"
    )
    .select_as::<TeamLink>()
    .await
}

async fn table_count(table: &str) -> laravel::Result<u64> {
    db::table(table).count().await
}

async fn verification_job_count() -> laravel::Result<usize> {
    #[derive(db::FromRow)]
    struct Payload {
        payload: String,
    }

    let rows: Vec<Payload> = db::query!("SELECT payload FROM jobs").select_as::<Payload>().await?;

    Ok(rows
        .into_iter()
        .filter(|row| {
            serde_json::from_str::<Value>(&row.payload)
                .ok()
                .and_then(|value| value["display_name"].as_str().map(str::to_owned))
                .is_some_and(|name| name.ends_with("VerifyYourEmail"))
        })
        .count())
}

async fn run_statement(sql: String) -> laravel::Result<()> {
    db::default_connection()?.query(AssertSqlSafe(sql)).statement().await?;

    Ok(())
}

fn sql_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

async fn install_fault(fault: &str, email: &str, team_name: &str) -> laravel::Result<()> {
    let email_literal = sql_literal(email);
    let team_literal = sql_literal(team_name);

    match fault {
        "user_insert" => {
            run_statement(
                "CREATE OR REPLACE FUNCTION t36_fail_user_insert() RETURNS trigger AS $$ \
                 BEGIN IF NEW.email = TG_ARGV[0] THEN RAISE EXCEPTION 't36 user insert fault'; END IF; \
                 RETURN NEW; END $$ LANGUAGE plpgsql"
                    .to_owned(),
            )
            .await?;
            run_statement(format!(
                "CREATE TRIGGER t36_fail_user_insert_trigger BEFORE INSERT ON users \
                 FOR EACH ROW EXECUTE FUNCTION t36_fail_user_insert({email_literal})"
            ))
            .await?;
        }
        "team_insert" => {
            run_statement(
                "CREATE OR REPLACE FUNCTION t36_fail_team_insert() RETURNS trigger AS $$ \
                 BEGIN IF NEW.name = TG_ARGV[0] THEN RAISE EXCEPTION 't36 team insert fault'; END IF; \
                 RETURN NEW; END $$ LANGUAGE plpgsql"
                    .to_owned(),
            )
            .await?;
            run_statement(format!(
                "CREATE TRIGGER t36_fail_team_insert_trigger BEFORE INSERT ON teams \
                 FOR EACH ROW EXECUTE FUNCTION t36_fail_team_insert({team_literal})"
            ))
            .await?;
        }
        "membership_insert" => {
            run_statement(
                "CREATE OR REPLACE FUNCTION t36_fail_membership_insert() RETURNS trigger AS $$ \
                 BEGIN IF EXISTS (SELECT 1 FROM users WHERE id = NEW.user_id AND email = TG_ARGV[0]) \
                 THEN RAISE EXCEPTION 't36 membership insert fault'; END IF; \
                 RETURN NEW; END $$ LANGUAGE plpgsql"
                    .to_owned(),
            )
            .await?;
            run_statement(format!(
                "CREATE TRIGGER t36_fail_membership_insert_trigger BEFORE INSERT ON team_user \
                 FOR EACH ROW EXECUTE FUNCTION t36_fail_membership_insert({email_literal})"
            ))
            .await?;
        }
        "current_team_update" => {
            run_statement(
                "CREATE OR REPLACE FUNCTION t36_fail_current_team_update() RETURNS trigger AS $$ \
                 BEGIN IF OLD.email = TG_ARGV[0] AND NEW.current_team_id IS NOT NULL \
                 THEN RAISE EXCEPTION 't36 current team fault'; END IF; \
                 RETURN NEW; END $$ LANGUAGE plpgsql"
                    .to_owned(),
            )
            .await?;
            run_statement(format!(
                "CREATE TRIGGER t36_fail_current_team_update_trigger BEFORE UPDATE OF current_team_id ON users \
                 FOR EACH ROW EXECUTE FUNCTION t36_fail_current_team_update({email_literal})"
            ))
            .await?;
        }
        other => panic!("unknown fault `{other}`"),
    }

    Ok(())
}

async fn remove_fault(fault: &str) -> laravel::Result<()> {
    match fault {
        "user_insert" => {
            run_statement("DROP TRIGGER IF EXISTS t36_fail_user_insert_trigger ON users".to_owned()).await?;
            run_statement("DROP FUNCTION IF EXISTS t36_fail_user_insert()".to_owned()).await?;
        }
        "team_insert" => {
            run_statement("DROP TRIGGER IF EXISTS t36_fail_team_insert_trigger ON teams".to_owned()).await?;
            run_statement("DROP FUNCTION IF EXISTS t36_fail_team_insert()".to_owned()).await?;
        }
        "membership_insert" => {
            run_statement("DROP TRIGGER IF EXISTS t36_fail_membership_insert_trigger ON team_user".to_owned()).await?;
            run_statement("DROP FUNCTION IF EXISTS t36_fail_membership_insert()".to_owned()).await?;
        }
        "current_team_update" => {
            run_statement("DROP TRIGGER IF EXISTS t36_fail_current_team_update_trigger ON users".to_owned()).await?;
            run_statement("DROP FUNCTION IF EXISTS t36_fail_current_team_update()".to_owned()).await?;
        }
        other => panic!("unknown fault `{other}`"),
    }

    Ok(())
}

async fn assert_no_verification_mail(app: &Application) -> laravel::Result<()> {
    assert_eq!(
        verification_job_count().await?,
        0,
        "verification email must not be queued"
    );

    let mail = mail::fake();
    app.command("queue:work --stop-when-empty").await.assert_successful();
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = database_queue_app)]
async fn guests_can_register(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/api/auth/register")
        .json(json!({
            "first_name": "Ada",
            "last_name": "Lovelace",
            "email": "ada@example.com",
            "password": "Secret123",
            "password_confirmation": "Secret123",
        }))
        .await;

    let user = User::query()
        .filter(User::email.eq("ada@example.com"))
        .first_or_fail()
        .await?;

    response
        .assert_created()
        .assert_json(json!({
            "success": true,
            "message": "M_AUTH_REGISTER",
            "data": { "id": user.id, "first_name": "Ada", "email_verified_at": null },
        }))
        .assert_json_missing_path("data.password")
        .assert_json_missing_path("data.remember_token")
        .assert_json_missing_path("data.token")
        .assert_json_missing_path("data.current_team_id")
        .assert_authenticated_as(&user);

    let body = response.json();
    let data = body["data"].as_object().expect("data is an object");
    let mut keys: Vec<&str> = data.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "created_at",
            "email",
            "email_verified_at",
            "first_name",
            "id",
            "last_name",
            "locale",
            "pending_email",
            "updated_at",
        ]
    );

    let links = team_links(user.id).await?;
    assert_eq!(links.len(), 1);
    let team = &links[0];
    assert_eq!(team.name, "Ada Lovelace");
    assert!(team.personal);
    assert_eq!(team.role, "owner");

    let saved = User::find_or_fail(user.id).await?;
    assert_eq!(saved.current_team_id, Some(team.team_id));
    assert_eq!(table_count("teams").await?, 1);
    assert_eq!(table_count("team_user").await?, 1);

    assert_eq!(verification_job_count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn invalid_registrations_list_each_field(app: Application) {
    app.post("/api/auth/register")
        .json(json!({ "email": "not-an-email", "password": "short" }))
        .await
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "E_VALIDATION_ERROR", "status": 422 }))
        .assert_invalid(&["first_name", "last_name", "email", "password"]);
}

#[laravel::test]
async fn an_invalid_or_taken_registration_adds_nothing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let links_before = team_links(user.id).await?;
    assert_eq!(links_before.len(), 1);
    let saved_before = User::find_or_fail(user.id).await?;

    let mail = mail::fake();

    app.post("/api/auth/register")
        .json(json!({
            "first_name": "Ada",
            "last_name": "Lovelace",
            "email": "weak@example.com",
            "password": "password",
            "password_confirmation": "password",
        }))
        .await
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "E_VALIDATION_ERROR", "status": 422 }))
        .assert_invalid(&["password"])
        .assert_guest();

    assert_eq!(table_count("users").await?, 1);
    assert_eq!(table_count("teams").await?, 1);
    assert_eq!(table_count("team_user").await?, 1);
    mail.assert_nothing_sent();

    app.post("/api/auth/register")
        .json(registration(&user.email))
        .await
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "E_VALIDATION_ERROR", "status": 422 }))
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "The email has already been taken.")])
        .assert_guest();

    assert_eq!(table_count("users").await?, 1);
    assert_eq!(table_count("teams").await?, 1);
    assert_eq!(table_count("team_user").await?, 1);
    assert_eq!(team_links(user.id).await?, links_before);
    let saved_after = User::find_or_fail(user.id).await?;
    assert_eq!(saved_after.current_team_id, saved_before.current_team_id);
    assert_eq!(saved_after.email, user.email);
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = database_queue_app)]
async fn a_failed_registration_write_rolls_back_the_whole_sign_up(app: Application) -> laravel::Result<()> {
    for (index, fault) in ["user_insert", "team_insert", "membership_insert", "current_team_update"]
        .into_iter()
        .enumerate()
    {
        let last_name = format!("A36{index}");
        let email = format!("t36-api-{index}@example.com");
        let team_name = format!("Ada {last_name}");

        install_fault(fault, &email, &team_name).await?;

        let response = app
            .post("/api/auth/register")
            .json(json!({
                "first_name": "Ada",
                "last_name": last_name,
                "email": email,
                "password": "Secret123",
                "password_confirmation": "Secret123",
            }))
            .await;

        remove_fault(fault).await?;

        assert_eq!(
            response.status().as_u16(),
            500,
            "fault `{fault}` did not fail the request"
        );
        response.assert_json(json!({ "success": false, "message": "E_SERVER_ERROR", "status": 500 }));

        assert_eq!(
            db::query!("SELECT COUNT(*) FROM users WHERE email = {email}")
                .scalar::<i64>()
                .await?
                .unwrap_or(0),
            0,
            "{fault}: no user may remain"
        );
        assert_eq!(table_count("users").await?, 0, "{fault}: no user may remain");
        assert_eq!(table_count("teams").await?, 0, "{fault}: no team may remain");
        assert_eq!(table_count("team_user").await?, 0, "{fault}: no membership may remain");
        assert_no_verification_mail(&app).await?;
    }

    Ok(())
}
