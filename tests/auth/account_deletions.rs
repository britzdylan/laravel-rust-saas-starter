use std::sync::{Arc, Mutex};

use app::actions::account_deletion::{ClosureStep, ClosureSteps};
use app::actions::team_deletion::{TeamClosureStep, TeamClosureSteps};
use app::events::teams::MemberRemoved;
use app::http::handlers::{account_deletions, dashboard, team_dashboards};
use app::mail::AccountDeleted;
use app::models::{Team, User};
use laravel::db::{self, col};
use laravel::event;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{mail, storage};

const PASSWORD: &str = "Secret123";

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").password(PASSWORD))
        .create()
        .await
}

async fn log_in(app: &Application, user: &User, password: &str) -> TestResponse {
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", password)])
        .await
}

async fn insert_session(user_id: u64, id: &str) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO sessions (id, user_id, payload, last_activity) VALUES ({id}, {user_id}, '', CURRENT_TIMESTAMP)"
    )
    .insert()
    .await?;

    Ok(())
}

async fn insert_token(user_id: u64, name: &str) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO personal_access_tokens (user_id, name, token, scopes, created_at) VALUES ({user_id}, {name}, 'token', '[]', CURRENT_TIMESTAMP)"
    )
    .insert()
    .await?;

    Ok(())
}

async fn count_rows(table: &str, user_id: u64) -> laravel::Result<u64> {
    db::table(table).filter(col("user_id").eq(user_id)).count().await
}

fn avatar(user_id: u64) -> String {
    format!("users/{user_id}/avatar.png")
}

async fn user_named(first: &'static str, last: &'static str) -> laravel::Result<User> {
    User::factory()
        .state(move |user, _| user.first_name(first).last_name(last).password(PASSWORD))
        .create()
        .await
}

async fn current_team_of(user: &User) -> laravel::Result<Team> {
    let user = User::find_or_fail(user.id).await?;
    let team_id = user
        .current_team_id
        .ok_or_else(|| laravel::Error::msg("the user has no current team"))?;

    Team::find_or_fail(team_id).await
}

async fn set_current_team(user: &User, team_id: u64) -> laravel::Result<User> {
    let mut row = User::find_or_fail(user.id).await?;
    update!(row {
        current_team_id: Some(team_id)
    })
    .await?;

    Ok(row)
}

#[derive(Debug, PartialEq, db::FromRow)]
struct MembershipRow {
    user_id: u64,
    role: String,
}

async fn memberships(team_id: u64) -> laravel::Result<Vec<MembershipRow>> {
    db::query!("SELECT user_id, role::text AS role FROM team_user WHERE team_id = {team_id} ORDER BY user_id")
        .select_as::<MembershipRow>()
        .await
}

async fn team_membership_count(team_id: u64) -> laravel::Result<u64> {
    db::table("team_user").filter(col("team_id").eq(team_id)).count().await
}

type TeamCalls = Arc<Mutex<Vec<(&'static str, u64)>>>;

fn recording_steps(names: &[&'static str]) -> (TeamClosureSteps, TeamCalls) {
    let calls: TeamCalls = Arc::new(Mutex::new(Vec::new()));
    let steps: Vec<(&'static str, TeamClosureStep)> = names
        .iter()
        .map(|&name| {
            let calls = Arc::clone(&calls);
            let step: TeamClosureStep = Arc::new(move |context| {
                let calls = Arc::clone(&calls);
                Box::pin(async move {
                    calls.lock().unwrap().push((name, context.team_id));
                    Ok(())
                })
            });

            (name, step)
        })
        .collect();

    (TeamClosureSteps(steps), calls)
}

fn rows_as_tuples(rows: Vec<MembershipRow>) -> Vec<(u64, String)> {
    rows.into_iter().map(|row| (row.user_id, row.role)).collect()
}

#[laravel::test]
async fn a_signed_in_user_sees_the_delete_account_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/delete-account")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/DeleteAccount");

    Ok(())
}

#[laravel::test]
async fn users_can_delete_their_account(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;
    let other = User::factory()
        .state(|user, _| user.password(PASSWORD))
        .create()
        .await?;

    disk.put(&avatar(user.id), "avatar").await?;
    disk.put(&avatar(other.id), "other avatar").await?;
    insert_session(user.id, "session-of-ada").await?;
    insert_token(user.id, "ada-token").await?;
    insert_session(other.id, "session-of-other").await?;
    insert_token(other.id, "other-token").await?;

    let mail = mail::fake();
    let session = log_in(&app, &user, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());
    let second_session = log_in(&app, &user, PASSWORD).await;
    second_session.assert_redirect_to_route(dashboard::show, ());

    let email = user.email.clone();
    let response = app
        .post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await;

    response
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.")
        .assert_guest();
    app.get("/dashboard").with_cookies_from(&response).await.assert_guest();
    app.get("/dashboard")
        .with_cookies_from(&second_session)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    assert!(User::find_or_fail(user.id).await.is_err());
    assert_eq!(count_rows("sessions", user.id).await?, 0);
    assert_eq!(count_rows("personal_access_tokens", user.id).await?, 0);
    disk.assert_missing(&avatar(user.id)).await;

    User::find_or_fail(other.id).await?;
    assert_eq!(count_rows("sessions", other.id).await?, 1);
    assert_eq!(count_rows("personal_access_tokens", other.id).await?, 1);
    disk.assert_exists(&avatar(other.id)).await;

    mail.assert_queued_times::<AccountDeleted>(1);
    mail.assert_queued_where::<AccountDeleted>(|sent| {
        sent.has_to(&email)
            && sent.subject() == "Your account has been deleted"
            && sent.html().is_some_and(|html| {
                html.contains("Hi Ada,") && html.contains("All of your data and active sessions have been removed.")
            })
    });

    log_in(&app, &user, PASSWORD)
        .await
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "These credentials do not match our records.")])
        .assert_guest();
    log_in(&app, &other, PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&other);

    Ok(())
}

#[laravel::test]
async fn a_failed_closure_step_keeps_the_account(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    disk.put(&avatar(user.id), "avatar").await?;
    insert_session(user.id, "session-of-ada").await?;
    insert_token(user.id, "ada-token").await?;

    let ran = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let first: ClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push("first");
                // This write must roll back with the transaction when a later step fails.
                db::query!("DELETE FROM personal_access_tokens WHERE user_id = {context.user_id}")
                    .delete()
                    .await?;
                Ok(())
            })
        })
    };
    let failing: ClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |_context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push("second");
                Err(laravel::Error::msg("closure step failed"))
            })
        })
    };
    let third: ClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |_context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push("third");
                Ok(())
            })
        })
    };
    app.swap(ClosureSteps(vec![
        ("first", first),
        ("second", failing),
        ("third", third),
    ]));

    let mail = mail::fake();
    let session = log_in(&app, &user, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to_route(account_deletions::edit, ())
        .assert_session_has("status", "We couldn't delete your account. Please try again.")
        .assert_authenticated_as(&user);

    assert_eq!(*ran.lock().unwrap(), ["first", "second"]);
    User::find_or_fail(user.id).await?;
    assert_eq!(count_rows("sessions", user.id).await?, 1);
    assert_eq!(count_rows("personal_access_tokens", user.id).await?, 1);
    disk.assert_exists(&avatar(user.id)).await;
    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&session)
        .await
        .assert_ok();
    mail.assert_nothing_sent();

    log_in(&app, &user, PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_deletes_nothing(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    disk.put(&avatar(user.id), "avatar").await?;
    insert_session(user.id, "session-of-ada").await?;
    insert_token(user.id, "ada-token").await?;

    let mail = mail::fake();
    let second_session = log_in(&app, &user, PASSWORD).await;
    let session = log_in(&app, &user, PASSWORD).await;

    let response = app
        .post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", "Wrong12345")])
        .await;

    response
        .assert_redirect_to("/settings/delete-account")
        .assert_invalid(&["current_password"])
        .assert_invalid_messages(&[("current_password", "The password is incorrect.")])
        .assert_authenticated_as(&user);
    response.assert_session_missing_input("current_password");

    User::find_or_fail(user.id).await?;
    assert_eq!(count_rows("sessions", user.id).await?, 1);
    assert_eq!(count_rows("personal_access_tokens", user.id).await?, 1);
    disk.assert_exists(&avatar(user.id)).await;
    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&response)
        .await
        .assert_ok();
    app.get(dashboard_of(&user).await?)
        .with_cookies_from(&second_session)
        .await
        .assert_ok();
    mail.assert_nothing_sent();

    log_in(&app, &user, PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn an_empty_password_deletes_nothing(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    disk.put(&avatar(user.id), "avatar").await?;
    insert_session(user.id, "session-of-ada").await?;
    insert_token(user.id, "ada-token").await?;

    let mail = mail::fake();
    let session = log_in(&app, &user, PASSWORD).await;

    let forms: [&[(&str, &str)]; 2] = [&[("current_password", "")], &[]];

    for form in forms {
        app.post("/settings/delete-account")
            .with_cookies_from(&session)
            .from("/settings/delete-account")
            .form(form.to_vec())
            .await
            .assert_redirect_to("/settings/delete-account")
            .assert_invalid(&["current_password"])
            .assert_invalid_messages(&[("current_password", "The current password field is required.")]);
    }

    User::find_or_fail(user.id).await?;
    assert_eq!(count_rows("sessions", user.id).await?, 1);
    assert_eq!(count_rows("personal_access_tokens", user.id).await?, 1);
    disk.assert_exists(&avatar(user.id)).await;
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn adding_an_owner_unblocks_account_deletion(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let grace = user_named("Grace", "Hopper").await?;
    let ada_personal = current_team_of(&ada).await?;
    let grace_current_team = User::find_or_fail(grace.id).await?.current_team_id;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    let session = log_in(&app, &ada, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    app.patch(format!("/teams/{}/members/{}", acme.id, grace.id))
        .acting_as(&ada)
        .form([("role", "owner")])
        .await
        .assert_redirect_to(format!("/teams/{}/members", acme.id))
        .assert_session_has("status", "The member's role has been changed.");

    let email = ada.email.clone();
    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.")
        .assert_guest();

    assert!(User::find_or_fail(ada.id).await.is_err());
    assert!(Team::find_or_fail(ada_personal.id).await.is_err());
    assert_eq!(Team::find_or_fail(acme.id).await?.id, acme.id);
    assert_eq!(
        memberships(acme.id).await?,
        vec![MembershipRow {
            user_id: grace.id,
            role: "owner".to_owned(),
        }]
    );
    assert_eq!(count_rows("team_user", ada.id).await?, 0);
    assert_eq!(User::find_or_fail(grace.id).await?.current_team_id, grace_current_team);
    mail.assert_queued_times::<AccountDeleted>(1);
    mail.assert_queued_where::<AccountDeleted>(|sent| sent.has_to(&email));

    Ok(())
}

#[laravel::test]
async fn deleting_the_blocking_team_unblocks_account_deletion(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let ada = ada().await?;
    let grace = user_named("Grace", "Hopper").await?;
    let ada_personal = current_team_of(&ada).await?;
    let grace_personal = current_team_of(&grace).await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    set_current_team(&grace, acme.id).await?;

    let session = log_in(&app, &ada, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    app.delete(format!("/teams/{}/settings", acme.id))
        .acting_as(&ada)
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "The team has been deleted.");

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.")
        .assert_guest();

    assert!(User::find_or_fail(ada.id).await.is_err());
    assert!(Team::find_or_fail(ada_personal.id).await.is_err());
    assert!(Team::find_or_fail(acme.id).await.is_err());
    assert_eq!(team_membership_count(acme.id).await?, 0);
    assert_eq!(count_rows("team_user", ada.id).await?, 0);
    let grace_after = User::find_or_fail(grace.id).await?;
    assert_eq!(grace_after.current_team_id, None);
    app.get("/dashboard")
        .acting_as(&grace_after)
        .await
        .assert_redirect_to_route(team_dashboards::show, &grace_personal);

    Ok(())
}

#[laravel::test]
async fn the_only_owner_of_a_team_with_other_members_cannot_delete_the_account(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let mail = mail::fake();
    let ada = ada().await?;
    let grace = user_named("Grace", "Hopper").await?;
    let ada_personal = current_team_of(&ada).await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;
    let beta = Team::factory()
        .named("Beta")
        .owner(&grace)
        .member(&ada)
        .create()
        .await?;
    disk.put(&avatar(ada.id), "avatar").await?;
    insert_session(ada.id, "session-of-ada").await?;
    insert_token(ada.id, "ada-token").await?;

    let (steps, ran) = recording_steps(&["first", "second"]);
    app.swap(steps);

    let session = log_in(&app, &ada, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    let personal_memberships = memberships(ada_personal.id).await?;
    let acme_memberships = memberships(acme.id).await?;
    let beta_memberships = memberships(beta.id).await?;
    let sessions_before = count_rows("sessions", ada.id).await?;
    let tokens_before = count_rows("personal_access_tokens", ada.id).await?;

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to_route(account_deletions::edit, ())
        .assert_session_has(
            "status",
            "You are the only owner of a team with other members. Add another owner or delete the team before you delete your account.",
        )
        .assert_authenticated_as(&ada);

    assert!(ran.lock().unwrap().is_empty());
    User::find_or_fail(ada.id).await?;
    assert_eq!(Team::find_or_fail(ada_personal.id).await?.id, ada_personal.id);
    assert_eq!(Team::find_or_fail(acme.id).await?.id, acme.id);
    assert_eq!(Team::find_or_fail(beta.id).await?.id, beta.id);
    assert_eq!(memberships(ada_personal.id).await?, personal_memberships);
    assert_eq!(memberships(acme.id).await?, acme_memberships);
    assert_eq!(memberships(beta.id).await?, beta_memberships);
    assert_eq!(count_rows("sessions", ada.id).await?, sessions_before);
    assert_eq!(count_rows("personal_access_tokens", ada.id).await?, tokens_before);
    disk.assert_exists(&avatar(ada.id)).await;
    mail.assert_nothing_sent();

    app.get(dashboard_of(&ada).await?)
        .with_cookies_from(&session)
        .await
        .assert_ok();
    log_in(&app, &ada, PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&ada);

    Ok(())
}

#[laravel::test]
async fn deleting_the_account_deletes_teams_with_no_other_members_and_runs_closure_steps(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let ada_personal = current_team_of(&ada).await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let other = user_named("Bea", "Barker").await?;
    let other_personal = current_team_of(&other).await?;
    let other_team = Team::factory().named("Other").owner(&other).create().await?;
    let other_personal_memberships = memberships(other_personal.id).await?;
    let other_team_memberships = memberships(other_team.id).await?;

    let (steps, calls) = recording_steps(&["first", "second"]);
    app.swap(steps);

    let email = ada.email.clone();
    let session = log_in(&app, &ada, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.")
        .assert_guest();

    assert!(ada_personal.id < acme.id);
    assert!(User::find_or_fail(ada.id).await.is_err());
    assert!(Team::find_or_fail(ada_personal.id).await.is_err());
    assert!(Team::find_or_fail(acme.id).await.is_err());
    assert_eq!(count_rows("team_user", ada.id).await?, 0);
    assert_eq!(
        *calls.lock().unwrap(),
        vec![
            ("first", ada_personal.id),
            ("second", ada_personal.id),
            ("first", acme.id),
            ("second", acme.id),
        ]
    );
    mail.assert_queued_times::<AccountDeleted>(1);
    mail.assert_queued_where::<AccountDeleted>(|sent| sent.has_to(&email));

    User::find_or_fail(other.id).await?;
    assert_eq!(Team::find_or_fail(other_personal.id).await?.id, other_personal.id);
    assert_eq!(Team::find_or_fail(other_team.id).await?.id, other_team.id);
    assert_eq!(memberships(other_personal.id).await?, other_personal_memberships);
    assert_eq!(memberships(other_team.id).await?, other_team_memberships);

    Ok(())
}

#[laravel::test]
async fn deleting_the_account_leaves_other_teams(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let grace = user_named("Grace", "Hopper").await?;
    let bea = user_named("Bea", "Barker").await?;
    let ada_personal = current_team_of(&ada).await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .owner(&grace)
        .member(&bea)
        .create()
        .await?;
    let beta = Team::factory()
        .named("Beta")
        .owner(&grace)
        .member(&ada)
        .create()
        .await?;
    set_current_team(&grace, acme.id).await?;

    let events = event::fake();
    let (steps, calls) = recording_steps(&["first", "second"]);
    app.swap(steps);

    let acme_before = rows_as_tuples(memberships(acme.id).await?);
    let beta_before = rows_as_tuples(memberships(beta.id).await?);
    let expected_acme: Vec<(u64, String)> = acme_before
        .into_iter()
        .filter(|(user_id, _)| *user_id != ada.id)
        .collect();
    let expected_beta: Vec<(u64, String)> = beta_before
        .into_iter()
        .filter(|(user_id, _)| *user_id != ada.id)
        .collect();

    let session = log_in(&app, &ada, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.")
        .assert_guest();

    assert!(User::find_or_fail(ada.id).await.is_err());
    assert!(Team::find_or_fail(ada_personal.id).await.is_err());
    assert_eq!(Team::find_or_fail(acme.id).await?.id, acme.id);
    assert_eq!(Team::find_or_fail(beta.id).await?.id, beta.id);
    assert_eq!(count_rows("team_user", ada.id).await?, 0);
    assert_eq!(rows_as_tuples(memberships(acme.id).await?), expected_acme);
    assert_eq!(rows_as_tuples(memberships(beta.id).await?), expected_beta);
    assert_eq!(User::find_or_fail(grace.id).await?.current_team_id, Some(acme.id));
    assert_eq!(
        *calls.lock().unwrap(),
        vec![("first", ada_personal.id), ("second", ada_personal.id)]
    );

    events.assert_dispatched_times::<MemberRemoved>(2);
    events.assert_dispatched_where::<MemberRemoved>(|event| event.team_id == acme.id && event.user_id == ada.id);
    events.assert_dispatched_where::<MemberRemoved>(|event| event.team_id == beta.id && event.user_id == ada.id);
    events.assert_not_dispatched_where::<MemberRemoved>(|event| event.team_id == ada_personal.id);

    let queued = mail.queued::<AccountDeleted>();
    assert_eq!(queued.len(), 1);
    assert!(queued[0].has_to(&ada.email));
    assert!(!queued[0].has_to(&grace.email));
    assert!(!queued[0].has_to(&bea.email));

    Ok(())
}

#[laravel::test]
async fn personal_team_is_deleted_when_it_has_other_members(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let ada = ada().await?;
    let grace = user_named("Grace", "Hopper").await?;
    let ada_personal = current_team_of(&ada).await?;
    let grace_personal = current_team_of(&grace).await?;

    let team_id = ada_personal.id;
    let user_id = grace.id;
    db::query!("INSERT INTO team_user (team_id, user_id, role) VALUES ({team_id}, {user_id}, 'member')")
        .insert()
        .await?;
    set_current_team(&grace, ada_personal.id).await?;

    let (steps, calls) = recording_steps(&["first"]);
    app.swap(steps);

    let session = log_in(&app, &ada, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.")
        .assert_guest();

    assert!(User::find_or_fail(ada.id).await.is_err());
    assert!(Team::find_or_fail(ada_personal.id).await.is_err());
    assert_eq!(team_membership_count(ada_personal.id).await?, 0);
    assert_eq!(count_rows("team_user", ada.id).await?, 0);
    assert_eq!(count_rows("team_user", grace.id).await?, 1);
    let grace_after = User::find_or_fail(grace.id).await?;
    assert_eq!(grace_after.current_team_id, None);
    app.get("/dashboard")
        .acting_as(&grace_after)
        .await
        .assert_redirect_to_route(team_dashboards::show, &grace_personal);
    assert_eq!(*calls.lock().unwrap(), vec![("first", ada_personal.id)]);

    Ok(())
}

#[laravel::test]
async fn a_failed_team_closure_step_keeps_the_account(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let mail = mail::fake();
    let ada = ada().await?;
    let ada_personal = current_team_of(&ada).await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    disk.put(&avatar(ada.id), "avatar").await?;
    insert_session(ada.id, "session-of-ada").await?;
    insert_token(ada.id, "ada-token").await?;

    let ran: TeamCalls = Arc::new(Mutex::new(Vec::new()));
    let first: TeamClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push(("first", context.team_id));
                Ok(())
            })
        })
    };
    let second: TeamClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push(("second", context.team_id));
                Err(laravel::Error::msg("closure step failed"))
            })
        })
    };
    let third: TeamClosureStep = {
        let ran = Arc::clone(&ran);
        Arc::new(move |context| {
            let ran = Arc::clone(&ran);
            Box::pin(async move {
                ran.lock().unwrap().push(("third", context.team_id));
                Ok(())
            })
        })
    };
    app.swap(TeamClosureSteps(vec![
        ("first", first),
        ("second", second),
        ("third", third),
    ]));

    let session = log_in(&app, &ada, PASSWORD).await;
    session.assert_redirect_to_route(dashboard::show, ());

    let personal_memberships = memberships(ada_personal.id).await?;
    let acme_memberships = memberships(acme.id).await?;
    let sessions_before = count_rows("sessions", ada.id).await?;
    let tokens_before = count_rows("personal_access_tokens", ada.id).await?;

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to_route(account_deletions::edit, ())
        .assert_session_has("status", "We couldn't delete your account. Please try again.")
        .assert_authenticated_as(&ada);

    assert_eq!(
        *ran.lock().unwrap(),
        vec![("first", ada_personal.id), ("second", ada_personal.id)]
    );
    User::find_or_fail(ada.id).await?;
    assert_eq!(Team::find_or_fail(ada_personal.id).await?.id, ada_personal.id);
    assert_eq!(Team::find_or_fail(acme.id).await?.id, acme.id);
    assert_eq!(memberships(ada_personal.id).await?, personal_memberships);
    assert_eq!(memberships(acme.id).await?, acme_memberships);
    assert_eq!(count_rows("sessions", ada.id).await?, sessions_before);
    assert_eq!(count_rows("personal_access_tokens", ada.id).await?, tokens_before);
    disk.assert_exists(&avatar(ada.id)).await;
    mail.assert_nothing_sent();

    app.get(dashboard_of(&ada).await?)
        .with_cookies_from(&session)
        .await
        .assert_ok();
    log_in(&app, &ada, PASSWORD)
        .await
        .assert_redirect_to_route(dashboard::show, ())
        .assert_authenticated_as(&ada);

    Ok(())
}

/// The dashboard of the current team of the user.
async fn dashboard_of(user: &User) -> laravel::Result<String> {
    let user = User::find_or_fail(user.id).await?;
    let team_id = user
        .current_team_id
        .ok_or_else(|| laravel::Error::msg("the user has no current team"))?;

    Ok(format!("/teams/{team_id}/dashboard"))
}
