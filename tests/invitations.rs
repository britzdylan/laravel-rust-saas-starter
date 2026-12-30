use app::http::handlers::{team_dashboards, team_settings};
use app::mail::{TeamInvitation, VerifyYourEmail};
use app::models::{Team, User};
use laravel::db;
use laravel::hash;
use laravel::mail;
use laravel::rate_limit::TooManyAttempts;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

const PASSWORD: &str = "Secret123";
const INVITATION_SUBJECT: &str = "You're invited to join a team";

fn page_title(title: &str) -> String {
    format!("{title} · {}", laravel::config().app.name)
}

fn settings_url(team: &Team) -> String {
    format!("/teams/{}/settings", team.id)
}

fn invitations_url(team: &Team) -> String {
    format!("/teams/{}/invitations", team.id)
}

fn resend_url(team: &Team, invitation_id: u64) -> String {
    format!("/teams/{}/invitations/{invitation_id}/resend", team.id)
}

fn cancel_url(team: &Team, invitation_id: u64) -> String {
    format!("/teams/{}/invitations/{invitation_id}", team.id)
}

fn path_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);

    match rest.find('/') {
        Some(start) => rest[start..].to_owned(),
        None => "/".to_owned(),
    }
}

/// Asserts the link shape and returns its raw token.
fn invitation_token(url: &str, invitation_id: u64) -> String {
    let app_url = laravel::config().app.url.clone();
    let base = app_url.trim_end_matches('/');
    let prefix = format!("{base}/invitations/{invitation_id}/");

    assert!(
        url.starts_with(&prefix),
        "expected an invitation link under `{prefix}`, got `{url}`"
    );
    let token = url[prefix.len()..].to_owned();
    assert_eq!(token.len(), 64, "the token is 64 characters: `{token}`");
    assert!(
        token.chars().all(|c| c.is_ascii_alphanumeric()),
        "unexpected token `{token}`"
    );

    token
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct InvitationRow {
    id: u64,
    team_id: u64,
    email: String,
    role: String,
    token_hash: String,
    created_at: Timestamp,
    expires_at: Timestamp,
}

async fn invitation_rows(team_id: u64) -> laravel::Result<Vec<InvitationRow>> {
    db::query!(
        "SELECT id, team_id, email, role::text AS role, token_hash, created_at, expires_at \
         FROM invitations WHERE team_id = {team_id} ORDER BY email, id"
    )
    .select_as::<InvitationRow>()
    .await
}

async fn invitation_row(team_id: u64, email: &str) -> laravel::Result<InvitationRow> {
    let email = email.to_lowercase();

    db::query!(
        "SELECT id, team_id, email, role::text AS role, token_hash, created_at, expires_at \
         FROM invitations WHERE team_id = {team_id} AND email = {email}"
    )
    .select_one_as::<InvitationRow>()
    .await?
    .ok_or_else(|| laravel::Error::msg(format!("no invitation for `{email}`")))
}

async fn invitation_count() -> laravel::Result<u64> {
    db::table("invitations").count().await
}

async fn notification_count() -> laravel::Result<u64> {
    db::table("notifications").count().await
}

#[derive(Debug, Clone, PartialEq, db::FromRow)]
struct MembershipRow {
    user_id: u64,
    role: String,
}

async fn memberships(team_id: u64) -> laravel::Result<Vec<MembershipRow>> {
    db::query!("SELECT user_id, role::text AS role FROM team_user WHERE team_id = {team_id} ORDER BY user_id")
        .select_as::<MembershipRow>()
        .await
}

async fn member_role(team_id: u64, user_id: u64) -> laravel::Result<Option<String>> {
    let rows: Vec<MembershipRow> = db::query!(
        "SELECT user_id, role::text AS role FROM team_user WHERE team_id = {team_id} AND user_id = {user_id}"
    )
    .select_as::<MembershipRow>()
    .await?;

    Ok(rows.into_iter().next().map(|row| row.role))
}

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .email("ada@example.com")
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
                .password(PASSWORD)
        })
        .create()
        .await
}

async fn user_with_email(email: &str, first_name: &str, last_name: &str) -> laravel::Result<User> {
    let email = email.to_owned();
    let first_name = first_name.to_owned();
    let last_name = last_name.to_owned();

    User::factory()
        .state(move |user, _| {
            user.first_name(&first_name)
                .last_name(&last_name)
                .email(&email)
                .password(PASSWORD)
        })
        .create()
        .await
}

async fn send_invitation(app: &Application, owner: &User, team: &Team, email: &str) -> TestResponse {
    app.post(invitations_url(team))
        .acting_as(owner)
        .from(&settings_url(team))
        .form([("email", email)])
        .await
}

async fn resend_invitation(app: &Application, owner: &User, team: &Team, invitation_id: u64) -> TestResponse {
    app.post(resend_url(team, invitation_id)).acting_as(owner).await
}

async fn cancel_invitation(app: &Application, owner: &User, team: &Team, invitation_id: u64) -> TestResponse {
    app.delete(cancel_url(team, invitation_id)).acting_as(owner).await
}

fn assert_error_page(response: &TestResponse, status: u16) {
    response
        .assert_status(status)
        .assert_inertia()
        .component("Error")
        .equals("error.status", status);
}

fn latest_invitation_link(mail: &laravel::mail::MailFake, address: &str, invitation_id: u64) -> String {
    assert!(
        mail.sent::<TeamInvitation>().is_empty(),
        "TeamInvitation was sent synchronously"
    );
    let queued = mail.queued::<TeamInvitation>();
    let sent = queued
        .iter()
        .rev()
        .find(|sent| sent.has_to(address))
        .unwrap_or_else(|| panic!("no TeamInvitation queued to `{address}` for invitation {invitation_id}"));

    sent.mailable().url.clone()
}

fn queued_invitations_to(
    mail: &laravel::mail::MailFake,
    address: &str,
) -> Vec<laravel::mail::QueuedEmail<TeamInvitation>> {
    mail.queued::<TeamInvitation>()
        .into_iter()
        .filter(|sent| sent.has_to(address))
        .collect()
}

fn verification_link(mail: &laravel::mail::MailFake, address: &str) -> String {
    assert!(
        mail.sent::<VerifyYourEmail>().is_empty(),
        "VerifyYourEmail was sent synchronously"
    );
    mail.queued::<VerifyYourEmail>()
        .into_iter()
        .find(|sent| sent.has_to(address))
        .unwrap_or_else(|| panic!("no VerifyYourEmail queued to `{address}`"))
        .mailable()
        .url
        .clone()
}

fn mask_invitation(content: &str, id: u64, token: &str) -> String {
    content
        .replace(token, "{token}")
        .replace(&format!("/invitations/{id}/"), "/invitations/{invitation}/")
}

#[laravel::test]
async fn accepting_an_invitation_creates_one_member_and_deletes_it(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let started = laravel::now();
    let mail = mail::fake();
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let page = app.get(settings_url(&acme)).acting_as(&ada).await;
    page.assert_ok().assert_head().title(&page_title("Team settings"));
    page.assert_inertia()
        .component("teams/Settings")
        .equals("invitations", json!([]));

    send_invitation(&app, &ada, &acme, "Grace@Example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");

    let rows = invitation_rows(acme.id).await?;
    assert_eq!(rows.len(), 1);
    let row = rows[0].clone();
    assert_eq!(row.team_id, acme.id);
    assert_eq!(row.email, "grace@example.com");
    assert_eq!(row.role, "member");
    assert_eq!(row.created_at, started.timestamp());
    assert_eq!(row.expires_at, started.plus(7.days()).timestamp());

    let link = latest_invitation_link(&mail, "grace@example.com", row.id);
    let token = invitation_token(&link, row.id);
    assert_ne!(row.token_hash, token);
    assert!(!row.token_hash.contains(&token));
    assert!(hash::check(&token, &row.token_hash).await);

    mail.assert_queued_times::<TeamInvitation>(1);
    assert!(
        mail.sent::<TeamInvitation>().is_empty(),
        "TeamInvitation was sent synchronously"
    );
    mail.assert_queued_where::<TeamInvitation>(|sent| {
        let escaped = link.replace('&', "&amp;");

        sent.has_to("grace@example.com")
            && sent.subject() == INVITATION_SUBJECT
            && sent.mailable().team_name == "Acme"
            && sent.mailable().days == 7
            && sent.mailable().url == link
            && sent.html().is_some_and(|html| {
                html.contains(&escaped)
                    && html.contains("Join Acme")
                    && html.contains("You have been invited to join Acme.")
                    && html.contains("Accept invitation")
                    && html.contains("This link expires in 7 days.")
            })
            && sent.text().is_some_and(|text| {
                text.contains(&link)
                    && text.contains("You have been invited to join Acme.")
                    && text.contains("Accept invitation")
                    && text.contains("This link expires in 7 days.")
            })
    });

    app.get(settings_url(&acme))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("teams/Settings")
        .equals("invitations", json!([{ "id": row.id, "email": "grace@example.com" }]));

    // The invited person registers after the invitation, so US1.1 had no account at send time.
    let grace = user_with_email("grace@example.com", "Grace", "Hopper").await?;
    let invitation_path = path_of(&link);
    let accept_path = format!("{invitation_path}/accept");
    let decline_path = format!("{invitation_path}/decline");

    let page = app.get(&invitation_path).acting_as(&grace).await;
    page.assert_ok().assert_head().title(&page_title("Join Acme"));
    page.assert_inertia()
        .component("invitations/Show")
        .equals("team_name", "Acme")
        .equals("accept_url", accept_path.as_str())
        .equals("decline_url", decline_path.as_str());

    app.post(&accept_path)
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");

    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));
    assert_eq!(
        memberships(acme.id).await?,
        vec![
            MembershipRow {
                user_id: ada.id,
                role: "owner".to_owned(),
            },
            MembershipRow {
                user_id: grace.id,
                role: "member".to_owned(),
            },
        ]
    );
    assert!(invitation_rows(acme.id).await?.is_empty());
    assert_eq!(User::find_or_fail(grace.id).await?.current_team_id, Some(acme.id));

    app.get(settings_url(&acme))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("teams/Settings")
        .equals("invitations", json!([]));

    app.get(&invitation_path)
        .acting_as(&grace)
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);

    app.post(&accept_path)
        .acting_as(&grace)
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);
    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));
    assert_eq!(memberships(acme.id).await?.len(), 2);

    Ok(())
}

#[laravel::test]
async fn a_new_person_signs_up_verifies_and_accepts(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    send_invitation(&app, &ada, &acme, "grace@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");

    let row = invitation_row(acme.id, "grace@example.com").await?;
    let link = latest_invitation_link(&mail, "grace@example.com", row.id);
    invitation_token(&link, row.id);
    let invitation_path = path_of(&link);
    let accept_path = format!("{invitation_path}/accept");

    let guest = app.get(&invitation_path).await;
    guest.assert_redirect_to("/login");

    let registered = app
        .post("/register")
        .with_cookies_from(&guest)
        .form([
            ("first_name", "Grace"),
            ("last_name", "Hopper"),
            ("email", "grace@example.com"),
            ("password", PASSWORD),
            ("password_confirmation", PASSWORD),
        ])
        .await;
    registered.assert_redirect_to("/verify-email");

    assert_eq!(mail.queued::<VerifyYourEmail>().len(), 1);
    let verify_link = verification_link(&mail, "grace@example.com");

    let verified = app.get(&verify_link).with_cookies_from(&registered).await;
    verified
        .assert_redirect_to(&invitation_path)
        .assert_session_has("status", "Your email is verified.");

    let grace = User::query()
        .filter(User::email.eq("grace@example.com"))
        .first_or_fail()
        .await?;
    assert_ne!(grace.email, ada.email);
    assert_eq!(grace.current_team_id.map(|id| id == acme.id), Some(false));

    let page = app.get(&invitation_path).acting_as(&grace).await;
    page.assert_ok().assert_head().title(&page_title("Join Acme"));
    page.assert_inertia()
        .component("invitations/Show")
        .equals("team_name", "Acme")
        .equals("accept_url", accept_path.as_str())
        .equals("decline_url", format!("{invitation_path}/decline").as_str());

    app.post(&accept_path)
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");

    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));
    assert!(invitation_rows(acme.id).await?.is_empty());
    assert_eq!(User::find_or_fail(grace.id).await?.current_team_id, Some(acme.id));

    app.get(&invitation_path)
        .acting_as(&grace)
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);

    app.get(settings_url(&acme))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("teams/Settings")
        .equals("invitations", json!([]));

    Ok(())
}

#[laravel::test]
async fn an_existing_user_accepts_and_declines(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let grace = grace().await?;
    let personal = User::find_or_fail(grace.id)
        .await?
        .current_team_id
        .expect("Grace has a personal team");
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    // US3.2: decline the first invitation as Grace.
    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");

    let row = invitation_row(acme.id, &grace.email).await?;
    let first_link = latest_invitation_link(&mail, &grace.email, row.id);
    invitation_token(&first_link, row.id);
    let first_path = path_of(&first_link);

    let guest = app.get(&first_path).await;
    guest.assert_redirect_to("/login");

    let session = app
        .post("/login")
        .with_cookies_from(&guest)
        .form([("email", grace.email.as_str()), ("password", PASSWORD)])
        .await;
    session.assert_redirect_to(&first_path).assert_authenticated_as(&grace);

    let page = app.get(&first_path).with_cookies_from(&session).await;
    page.assert_ok();
    page.assert_inertia().component("invitations/Show");

    app.post(format!("{first_path}/decline"))
        .acting_as(&grace)
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "You declined the invitation.");

    assert!(invitation_rows(acme.id).await?.is_empty());
    assert_eq!(member_role(acme.id, grace.id).await?, None);
    assert_eq!(memberships(acme.id).await?.len(), 1);
    assert_eq!(User::find_or_fail(grace.id).await?.current_team_id, Some(personal));

    app.get("/dashboard")
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(team_dashboards::show, personal);

    app.get(&first_path)
        .acting_as(&grace)
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);

    app.get(settings_url(&acme))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("teams/Settings")
        .equals("invitations", json!([]));

    // US3.1: invite Grace again and accept.
    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");

    let second_row = invitation_row(acme.id, &grace.email).await?;
    let second_link = latest_invitation_link(&mail, &grace.email, second_row.id);
    invitation_token(&second_link, second_row.id);
    let second_path = path_of(&second_link);

    let guest = app.get(&second_path).await;
    guest.assert_redirect_to("/login");

    let session = app
        .post("/login")
        .with_cookies_from(&guest)
        .form([("email", grace.email.as_str()), ("password", PASSWORD)])
        .await;
    session.assert_redirect_to(&second_path);

    app.get(&second_path)
        .with_cookies_from(&session)
        .await
        .assert_ok()
        .assert_inertia()
        .component("invitations/Show");

    app.post(format!("{second_path}/accept"))
        .acting_as(&grace)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");

    assert_eq!(member_role(acme.id, grace.id).await?.as_deref(), Some("member"));
    assert_eq!(
        memberships(acme.id).await?,
        vec![
            MembershipRow {
                user_id: ada.id,
                role: "owner".to_owned(),
            },
            MembershipRow {
                user_id: grace.id,
                role: "member".to_owned(),
            },
        ]
    );
    assert!(invitation_rows(acme.id).await?.is_empty());
    assert_eq!(User::find_or_fail(grace.id).await?.current_team_id, Some(acme.id));

    app.get(&second_path)
        .acting_as(&grace)
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);

    app.get(settings_url(&acme))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("teams/Settings")
        .equals("invitations", json!([]));

    Ok(())
}

#[laravel::test]
async fn an_invitation_answer_and_email_are_the_same_with_or_without_an_account(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let grace = User::factory()
        .state(|user, _| {
            user.first_name("Grace")
                .last_name("Hopper")
                .email("grace@example.com")
                .locale("en")
        })
        .create()
        .await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    send_invitation(&app, &ada, &acme, "new@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");

    let grace_response = send_invitation(&app, &ada, &acme, &grace.email).await;
    grace_response
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");

    let rows = invitation_rows(acme.id).await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows.iter()
            .map(|row| (row.email.as_str(), row.role.as_str()))
            .collect::<Vec<_>>(),
        vec![("grace@example.com", "member"), ("new@example.com", "member")]
    );
    assert_eq!(notification_count().await?, 0);

    let new_row = invitation_row(acme.id, "new@example.com").await?;
    let grace_row = invitation_row(acme.id, &grace.email).await?;
    mail.assert_queued_times::<TeamInvitation>(2);
    assert!(
        mail.sent::<TeamInvitation>().is_empty(),
        "TeamInvitation was sent synchronously"
    );
    let new_sent = queued_invitations_to(&mail, "new@example.com")
        .pop()
        .expect("an invitation email to the new address");
    let grace_sent = queued_invitations_to(&mail, &grace.email)
        .pop()
        .expect("an invitation email to the existing address");

    assert_eq!(new_sent.subject(), INVITATION_SUBJECT);
    assert_eq!(grace_sent.subject(), INVITATION_SUBJECT);
    assert_eq!(new_sent.mailable().team_name, "Acme");
    assert_eq!(grace_sent.mailable().team_name, "Acme");
    assert_eq!(new_sent.mailable().days, 7);
    assert_eq!(grace_sent.mailable().days, 7);
    assert!(new_sent.html().is_some_and(|html| html.contains("Join Acme")));
    assert!(grace_sent.html().is_some_and(|html| html.contains("Join Acme")));
    assert!(
        new_sent
            .text()
            .is_some_and(|text| text.contains("This link expires in 7 days."))
    );
    assert!(
        grace_sent
            .text()
            .is_some_and(|text| text.contains("This link expires in 7 days."))
    );

    let new_link = new_sent.mailable().url.clone();
    let grace_link = grace_sent.mailable().url.clone();
    let new_token = invitation_token(&new_link, new_row.id);
    let grace_token = invitation_token(&grace_link, grace_row.id);

    let new_html = new_sent.html().expect("HTML for the new address");
    let grace_html = grace_sent.html().expect("HTML for the existing address");
    assert_eq!(
        mask_invitation(new_html, new_row.id, &new_token),
        mask_invitation(grace_html, grace_row.id, &grace_token)
    );

    let new_text = new_sent.text().expect("text for the new address");
    let grace_text = grace_sent.text().expect("text for the existing address");
    assert_eq!(
        mask_invitation(new_text, new_row.id, &new_token),
        mask_invitation(grace_text, grace_row.id, &grace_token)
    );

    // The existing account receives no in-app notification.
    assert_eq!(notification_count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_different_user_cannot_open_accept_or_decline_an_invitation(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let grace = grace().await?;
    let bea = user_with_email("bea@example.com", "Bea", "Barker").await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    send_invitation(&app, &ada, &acme, &grace.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");

    let row = invitation_row(acme.id, &grace.email).await?;
    let link = latest_invitation_link(&mail, &grace.email, row.id);
    invitation_token(&link, row.id);
    let invitation_path = path_of(&link);
    let accept_path = format!("{invitation_path}/accept");
    let decline_path = format!("{invitation_path}/decline");

    // US3.3: another existing signed-in user gets 403.
    for response in [
        app.get(&invitation_path).acting_as(&bea).await,
        app.post(&accept_path).acting_as(&bea).await,
        app.post(&decline_path).acting_as(&bea).await,
    ] {
        assert_error_page(&response, 403);
    }
    assert_eq!(member_role(acme.id, bea.id).await?, None);
    assert_eq!(invitation_row(acme.id, &grace.email).await?, row);

    // US2.3: a guest follows the link, signs up with another address, verifies, and returns to it.
    let guest = app.get(&invitation_path).await;
    guest.assert_redirect_to("/login");

    let registered = app
        .post("/register")
        .with_cookies_from(&guest)
        .form([
            ("first_name", "Other"),
            ("last_name", "Person"),
            ("email", "other@example.com"),
            ("password", PASSWORD),
            ("password_confirmation", PASSWORD),
        ])
        .await;
    registered.assert_redirect_to("/verify-email");

    let verify_link = verification_link(&mail, "other@example.com");
    let verified = app.get(&verify_link).with_cookies_from(&registered).await;
    verified.assert_redirect_to(&invitation_path);

    let other = User::query()
        .filter(User::email.eq("other@example.com"))
        .first_or_fail()
        .await?;
    let page = app.get(&invitation_path).acting_as(&other).await;
    assert_error_page(&page, 403);

    let response = app.post(&accept_path).acting_as(&other).await;
    assert_error_page(&response, 403);
    let response = app.post(&decline_path).acting_as(&other).await;
    assert_error_page(&response, 403);
    assert_eq!(member_role(acme.id, other.id).await?, None);
    assert_eq!(invitation_row(acme.id, &grace.email).await?, row);
    assert_eq!(memberships(acme.id).await?.len(), 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    Ok(())
}

#[laravel::test]
async fn inviting_a_current_member_or_an_already_invited_address_gives_a_field_error(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let grace = grace().await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    for submitted in ["ADA@Example.com", "GRACE@Example.com"] {
        send_invitation(&app, &ada, &acme, submitted)
            .await
            .assert_redirect_to_route(team_settings::edit, &acme)
            .assert_invalid(&["email"])
            .assert_invalid_messages(&[("email", "This person is already a member of this team.")])
            .assert_session_has_input("email", submitted);
    }
    assert!(invitation_rows(acme.id).await?.is_empty());
    mail.assert_nothing_sent();

    send_invitation(&app, &ada, &acme, "New@Example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let before = invitation_row(acme.id, "new@example.com").await?;
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    resend_invitation(&app, &ada, &acme, before.id)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent again.");
    let after_resend = invitation_row(acme.id, "new@example.com").await?;
    assert_eq!(mail.queued::<TeamInvitation>().len(), 2);

    send_invitation(&app, &ada, &acme, "NEW@example.COM")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_invalid(&["email"])
        .assert_invalid_messages(&[("email", "An invitation has already been sent to this email address.")])
        .assert_session_has_input("email", "NEW@example.COM");

    let unchanged = invitation_row(acme.id, "new@example.com").await?;
    assert_eq!(unchanged.id, after_resend.id);
    assert_eq!(unchanged.token_hash, after_resend.token_hash);
    assert_eq!(unchanged.expires_at, after_resend.expires_at);
    assert_eq!(invitation_count().await?, 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 2);

    Ok(())
}

#[laravel::test]
async fn an_invitation_link_works_once_and_fails_after_expiry_cancel_or_resend(
    app: Application,
) -> laravel::Result<()> {
    app.freeze_second();
    let mail = mail::fake();
    let ada = ada().await?;
    let grace_user = grace().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    // Expiry and resend.
    send_invitation(&app, &ada, &acme, &grace_user.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let first = invitation_row(acme.id, &grace_user.email).await?;
    let first_link = latest_invitation_link(&mail, &grace_user.email, first.id);
    let first_token = invitation_token(&first_link, first.id);
    let first_path = path_of(&first_link);
    let first_accept = format!("{first_path}/accept");
    let first_decline = format!("{first_path}/decline");

    app.get(&first_path)
        .acting_as(&grace_user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("invitations/Show");

    app.travel(6.days());
    app.get(&first_path)
        .acting_as(&grace_user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("invitations/Show");

    app.travel(1.day());
    app.travel(1.minute());
    assert_error_page(&app.get(&first_path).acting_as(&grace_user).await, 404);
    assert_error_page(&app.post(&first_accept).acting_as(&grace_user).await, 404);
    assert_error_page(&app.post(&first_decline).acting_as(&grace_user).await, 404);
    assert_eq!(invitation_row(acme.id, &grace_user.email).await?, first);
    assert_eq!(memberships(acme.id).await?.len(), 1);

    app.get(settings_url(&acme))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_inertia()
        .component("teams/Settings")
        .equals("invitations", json!([{ "id": first.id, "email": grace_user.email }]));

    resend_invitation(&app, &ada, &acme, first.id)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent again.");

    let resent = invitation_row(acme.id, &grace_user.email).await?;
    assert_eq!(resent.id, first.id);
    assert_eq!(resent.email, first.email);
    assert_ne!(resent.token_hash, first.token_hash);
    assert_eq!(resent.expires_at, laravel::now().plus(7.days()).timestamp());
    let second_link = latest_invitation_link(&mail, &grace_user.email, resent.id);
    let second_token = invitation_token(&second_link, resent.id);
    assert_ne!(second_token, first_token);
    assert!(hash::check(&second_token, &resent.token_hash).await);
    let second_path = path_of(&second_link);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 2);

    assert_error_page(&app.get(&first_path).acting_as(&grace_user).await, 404);
    assert_error_page(&app.post(&first_accept).acting_as(&grace_user).await, 404);
    app.get(&second_path)
        .acting_as(&grace_user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("invitations/Show");
    assert_eq!(invitation_row(acme.id, &grace_user.email).await?, resent);

    // US1.3 with no expiry in between: old link fails and the new link opens.
    let resend_user = user_with_email("resend@example.com", "Resend", "Person").await?;
    send_invitation(&app, &ada, &acme, &resend_user.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let resend_first = invitation_row(acme.id, &resend_user.email).await?;
    let resend_first_link = latest_invitation_link(&mail, &resend_user.email, resend_first.id);
    invitation_token(&resend_first_link, resend_first.id);

    app.travel(2.hours());
    resend_invitation(&app, &ada, &acme, resend_first.id)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent again.");
    let resend_second = invitation_row(acme.id, &resend_user.email).await?;
    assert_eq!(resend_second.id, resend_first.id);
    assert_ne!(resend_second.token_hash, resend_first.token_hash);
    assert_eq!(resend_second.expires_at, laravel::now().plus(7.days()).timestamp());
    let resend_second_link = latest_invitation_link(&mail, &resend_user.email, resend_second.id);
    invitation_token(&resend_second_link, resend_second.id);

    let emails_to_resend_user = queued_invitations_to(&mail, &resend_user.email).len();
    assert_eq!(emails_to_resend_user, 2);

    assert_error_page(&app.get(path_of(&resend_first_link)).acting_as(&resend_user).await, 404);
    app.get(path_of(&resend_second_link))
        .acting_as(&resend_user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("invitations/Show");

    // Wrong token, unknown ID, non-numeric ID, and cancel.
    let cancel_user = user_with_email("cancel@example.com", "Cancel", "Person").await?;
    send_invitation(&app, &ada, &acme, &cancel_user.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let cancel_row = invitation_row(acme.id, &cancel_user.email).await?;
    let cancel_link = latest_invitation_link(&mail, &cancel_user.email, cancel_row.id);
    invitation_token(&cancel_link, cancel_row.id);
    let cancel_path = path_of(&cancel_link);
    let cancel_token = invitation_token(&cancel_link, cancel_row.id);

    let wrong_token = "a".repeat(64);
    let wrong_path = format!("/invitations/{}/{wrong_token}", cancel_row.id);
    let wrong_accept = format!("{wrong_path}/accept");
    assert_error_page(&app.get(&wrong_path).acting_as(&cancel_user).await, 404);
    assert_error_page(&app.post(&wrong_accept).acting_as(&cancel_user).await, 404);
    assert_error_page(
        &app.get(format!("/invitations/999999999/{cancel_token}"))
            .acting_as(&cancel_user)
            .await,
        404,
    );
    assert_error_page(
        &app.post(format!("/invitations/999999999/{cancel_token}/accept"))
            .acting_as(&cancel_user)
            .await,
        404,
    );
    assert_error_page(
        &app.get(format!("/invitations/abc/{cancel_token}"))
            .acting_as(&cancel_user)
            .await,
        404,
    );
    assert_error_page(
        &app.post(format!("/invitations/abc/{cancel_token}/accept"))
            .acting_as(&cancel_user)
            .await,
        404,
    );
    assert_eq!(invitation_row(acme.id, &cancel_user.email).await?, cancel_row);

    let emails_before_cancel = mail.queued::<TeamInvitation>().len();
    cancel_invitation(&app, &ada, &acme, cancel_row.id)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been cancelled.");
    assert!(
        invitation_rows(acme.id)
            .await?
            .iter()
            .all(|row| row.id != cancel_row.id)
    );
    assert_eq!(mail.queued::<TeamInvitation>().len(), emails_before_cancel);
    assert_error_page(&app.get(&cancel_path).acting_as(&cancel_user).await, 404);
    assert_error_page(
        &app.post(format!("{cancel_path}/accept")).acting_as(&cancel_user).await,
        404,
    );

    send_invitation(&app, &ada, &acme, &cancel_user.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let new_cancel_row = invitation_row(acme.id, &cancel_user.email).await?;
    assert_ne!(new_cancel_row.id, cancel_row.id);
    assert_error_page(&app.get(&cancel_path).acting_as(&cancel_user).await, 404);

    // Declined row.
    let decline_user = user_with_email("decline@example.com", "Decline", "Person").await?;
    send_invitation(&app, &ada, &acme, &decline_user.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let decline_row = invitation_row(acme.id, &decline_user.email).await?;
    let decline_link = latest_invitation_link(&mail, &decline_user.email, decline_row.id);
    invitation_token(&decline_link, decline_row.id);
    let decline_path = path_of(&decline_link);

    app.post(format!("{decline_path}/decline"))
        .acting_as(&decline_user)
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_has("status", "You declined the invitation.");
    assert!(
        invitation_rows(acme.id)
            .await?
            .iter()
            .all(|row| row.id != decline_row.id)
    );
    assert_error_page(&app.get(&decline_path).acting_as(&decline_user).await, 404);
    assert_error_page(
        &app.post(format!("{decline_path}/accept"))
            .acting_as(&decline_user)
            .await,
        404,
    );
    assert_eq!(member_role(acme.id, decline_user.id).await?, None);

    // Accepted row: the second accept does not add a second membership.
    let accept_user = user_with_email("accept@example.com", "Accept", "Person").await?;
    send_invitation(&app, &ada, &acme, &accept_user.email)
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let accept_row = invitation_row(acme.id, &accept_user.email).await?;
    let accept_link = latest_invitation_link(&mail, &accept_user.email, accept_row.id);
    invitation_token(&accept_link, accept_row.id);
    let accept_path = path_of(&accept_link);
    let accept_accept = format!("{accept_path}/accept");

    app.post(&accept_accept)
        .acting_as(&accept_user)
        .await
        .assert_redirect_to_route(team_dashboards::show, &acme)
        .assert_session_has("status", "You joined Acme.");
    assert_eq!(member_role(acme.id, accept_user.id).await?.as_deref(), Some("member"));
    // The team has Ada and the accepted user; other invitees were not accepted.
    assert_eq!(memberships(acme.id).await?.len(), 2);

    assert_error_page(&app.get(&accept_path).acting_as(&accept_user).await, 404);
    assert_error_page(&app.post(&accept_accept).acting_as(&accept_user).await, 404);
    assert_eq!(memberships(acme.id).await?.len(), 2);
    assert_eq!(member_role(acme.id, accept_user.id).await?.as_deref(), Some("member"));
    assert_eq!(member_role(acme.id, grace_user.id).await?, None);

    Ok(())
}

#[laravel::test]
async fn an_invitation_email_is_validated(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    let long = format!(
        "{}@{}.{}.{}.{}.com",
        "a".repeat(10),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(63),
        "e".repeat(48)
    );
    assert_eq!(long.len(), 255);

    let cases = [
        ("", "The email field is required."),
        ("not-an-email", "The email field must be a valid email address."),
        (
            long.as_str(),
            "The email field must not be greater than 254 characters.",
        ),
    ];

    for (email, message) in cases {
        let response = send_invitation(&app, &ada, &acme, email).await;
        response
            .assert_redirect_to_route(team_settings::edit, &acme)
            .assert_invalid(&["email"])
            .assert_invalid_messages(&[("email", message)]);
        if !email.is_empty() {
            response.assert_session_has_input("email", email);
        }
    }

    assert!(invitation_rows(acme.id).await?.is_empty());
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn sending_or_resending_an_invitation_is_limited_per_address(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    send_invitation(&app, &ada, &acme, "limit@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let row = invitation_row(acme.id, "limit@example.com").await?;

    for _ in 0..2 {
        resend_invitation(&app, &ada, &acme, row.id)
            .await
            .assert_redirect_to_route(team_settings::edit, &acme)
            .assert_session_has("status", "The invitation has been sent again.");
    }
    let after_third = invitation_row(acme.id, "limit@example.com").await?;
    assert_eq!(mail.queued::<TeamInvitation>().len(), 3);

    let refused = resend_invitation(&app, &ada, &acme, row.id).await;
    refused
        .assert_status(429)
        .assert_error::<TooManyAttempts>()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 429);

    let unchanged = invitation_row(acme.id, "limit@example.com").await?;
    assert_eq!(unchanged.id, after_third.id);
    assert_eq!(unchanged.token_hash, after_third.token_hash);
    assert_eq!(unchanged.expires_at, after_third.expires_at);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 3);

    // The same count is shared with the other email actions.
    for _ in 0..3 {
        app.post("/forgot-password")
            .form([("email", "shared@example.com")])
            .await
            .assert_redirect();
    }
    let response = send_invitation(&app, &ada, &acme, "shared@example.com").await;
    response
        .assert_status(429)
        .assert_error::<TooManyAttempts>()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 429);
    assert_eq!(invitation_count().await?, 1);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 3);

    Ok(())
}

#[laravel::test]
async fn only_team_owners_can_manage_invitations(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let grace = grace().await?;
    let outsider = user_with_email("outsider@example.com", "Out", "Sider").await?;
    let unverified = User::factory()
        .unverified()
        .state(|user, _| user.email("unverified@example.com"))
        .create()
        .await?;
    let acme = Team::factory()
        .named("Acme")
        .owner(&ada)
        .member(&grace)
        .create()
        .await?;

    send_invitation(&app, &ada, &acme, "target@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let row = invitation_row(acme.id, "target@example.com").await?;
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    // A member gets 403 on each action.
    assert_error_page(&send_invitation(&app, &grace, &acme, "other@example.com").await, 403);
    assert_error_page(&resend_invitation(&app, &grace, &acme, row.id).await, 403);
    assert_error_page(&cancel_invitation(&app, &grace, &acme, row.id).await, 403);

    // A signed-in user who is not a member gets 404.
    assert_error_page(&send_invitation(&app, &outsider, &acme, "other@example.com").await, 404);
    assert_error_page(&resend_invitation(&app, &outsider, &acme, row.id).await, 404);
    assert_error_page(&cancel_invitation(&app, &outsider, &acme, row.id).await, 404);

    // A guest is sent to /login.
    app.post(invitations_url(&acme))
        .form([("email", "other@example.com")])
        .await
        .assert_redirect_to("/login");
    app.post(resend_url(&acme, row.id)).await.assert_redirect_to("/login");
    app.delete(cancel_url(&acme, row.id)).await.assert_redirect_to("/login");

    // An unverified user is sent to /verify-email.
    app.post(invitations_url(&acme))
        .acting_as(&unverified)
        .form([("email", "other@example.com")])
        .await
        .assert_redirect_to("/verify-email");
    app.post(resend_url(&acme, row.id))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    app.delete(cancel_url(&acme, row.id))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");

    assert_eq!(invitation_row(acme.id, "target@example.com").await?, row);
    assert_eq!(invitation_count().await?, 1);
    assert_eq!(memberships(acme.id).await?.len(), 2);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    Ok(())
}

#[laravel::test]
async fn invitations_of_another_team_are_not_found(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let bea = user_with_email("bea@example.com", "Bea", "Barker").await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;
    let beta = Team::factory().named("Beta").owner(&bea).create().await?;

    send_invitation(&app, &bea, &beta, "beta-invitee@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &beta)
        .assert_session_has("status", "The invitation has been sent.");
    let beta_row = invitation_row(beta.id, "beta-invitee@example.com").await?;

    send_invitation(&app, &ada, &acme, "acme-invitee@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let acme_row = invitation_row(acme.id, "acme-invitee@example.com").await?;
    assert_eq!(mail.queued::<TeamInvitation>().len(), 2);

    for response in [
        app.post(format!("/teams/{}/invitations/{}/resend", acme.id, beta_row.id))
            .acting_as(&ada)
            .await,
        app.delete(format!("/teams/{}/invitations/{}", acme.id, beta_row.id))
            .acting_as(&ada)
            .await,
        app.post(format!("/teams/{}/invitations/{}/resend", beta.id, acme_row.id))
            .acting_as(&bea)
            .await,
        app.delete(format!("/teams/{}/invitations/{}", beta.id, acme_row.id))
            .acting_as(&bea)
            .await,
        app.post(format!("/teams/{}/invitations/999999999/resend", acme.id))
            .acting_as(&ada)
            .await,
        app.delete(format!("/teams/{}/invitations/999999999", acme.id))
            .acting_as(&ada)
            .await,
        app.post(format!("/teams/{}/invitations/abc/resend", acme.id))
            .acting_as(&ada)
            .await,
        app.delete(format!("/teams/{}/invitations/abc", acme.id))
            .acting_as(&ada)
            .await,
    ] {
        assert_error_page(&response, 404);
    }

    assert_eq!(invitation_row(beta.id, "beta-invitee@example.com").await?, beta_row);
    assert_eq!(invitation_row(acme.id, "acme-invitee@example.com").await?, acme_row);
    assert_eq!(invitation_count().await?, 2);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 2);

    Ok(())
}

#[laravel::test]
async fn guests_and_unverified_users_cannot_open_or_answer_an_invitation(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let ada = ada().await?;
    let acme = Team::factory().named("Acme").owner(&ada).create().await?;

    send_invitation(&app, &ada, &acme, "grace@example.com")
        .await
        .assert_redirect_to_route(team_settings::edit, &acme)
        .assert_session_has("status", "The invitation has been sent.");
    let row = invitation_row(acme.id, "grace@example.com").await?;
    let link = latest_invitation_link(&mail, "grace@example.com", row.id);
    invitation_token(&link, row.id);
    let invitation_path = path_of(&link);
    let accept_path = format!("{invitation_path}/accept");
    let decline_path = format!("{invitation_path}/decline");

    // US2.4 / US3.4: guests are sent to /login.
    app.get(&invitation_path).await.assert_redirect_to("/login");
    app.post(&accept_path).await.assert_redirect_to("/login");
    app.post(&decline_path).await.assert_redirect_to("/login");
    assert_eq!(invitation_row(acme.id, "grace@example.com").await?, row);

    // US2.5: an unverified matching user is sent to /verify-email.
    let unverified = User::factory()
        .unverified()
        .state(|user, _| user.email("grace@example.com").password(PASSWORD))
        .create()
        .await?;
    let intended = app.get(&invitation_path).acting_as(&unverified).await;
    intended.assert_redirect_to("/verify-email");
    app.post(&accept_path)
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    app.post(&decline_path)
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    assert_eq!(invitation_row(acme.id, "grace@example.com").await?, row);
    assert_eq!(member_role(acme.id, unverified.id).await?, None);

    // After verification, the intended link opens the invitation page.
    app.post("/verify-email").acting_as(&unverified).await.assert_redirect();
    let verify_link = verification_link(&mail, "grace@example.com");
    let verified = app
        .get(&verify_link)
        .with_cookies_from(&intended)
        .acting_as(&unverified)
        .await;
    verified.assert_redirect_to(&invitation_path);

    let user = User::find_or_fail(unverified.id).await?;
    assert!(user.email_verified_at.is_some());

    app.get(&invitation_path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("invitations/Show");
    assert_eq!(invitation_row(acme.id, "grace@example.com").await?, row);
    assert_eq!(member_role(acme.id, unverified.id).await?, None);
    assert_eq!(mail.queued::<TeamInvitation>().len(), 1);

    Ok(())
}
