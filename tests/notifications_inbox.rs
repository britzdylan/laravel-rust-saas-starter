use app::mail::{VerifyYourEmail, Welcome};
use app::models::{InboxNotification, User};
use app::notifications::{Inbox, InboxMessage, PasswordChangedNotice, TeamInvited, WelcomeNotice};
use laravel::db;
use laravel::mail;
use laravel::notification;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn insert(
    user_id: u64,
    kind: &str,
    data: Value,
    created_at: &str,
    read_at: Option<&str>,
) -> laravel::Result<u64> {
    let id = db::query!(
        "INSERT INTO notifications (user_id, type, data, created_at, updated_at, read_at) \
         VALUES ({user_id}, {kind}, {data}, {created_at}::timestamp, {created_at}::timestamp, {read_at}::timestamptz) \
         RETURNING id"
    )
    .scalar::<u64>()
    .await?
    .expect("the inserted notification has an id");

    Ok(id)
}

fn list_items(body: Value) -> Vec<Value> {
    let data = &body["data"];
    let keys: Vec<&str> = data.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["notifications", "unread_count"]);

    data["notifications"].as_array().unwrap().clone()
}

fn assert_item_keys(item: &Value) {
    let mut keys: Vec<&str> = item.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["body", "created_at", "id", "title", "url"]);
}

fn urls_of(items: &[Value]) -> Vec<String> {
    items
        .iter()
        .map(|item| item["url"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test]
async fn the_bell_and_empty_inbox_show_for_a_signed_in_user(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;

    app.get(dashboard_of(&ada).await?)
        .acting_as(&ada)
        .await
        .assert_inertia()
        .component("Dashboard")
        .equals("unread_count", 0);

    app.get("/api/notifications")
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_NOTIFICATIONS",
            "data": { "notifications": [], "unread_count": 0 },
        }));

    Ok(())
}

#[laravel::test]
async fn unread_list_shows_only_the_readers_newest_notifications(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let grace = User::factory().create().await?;

    let welcome = insert(ada.id, "welcome", json!({}), "2026-12-20 10:00:00+00", None).await?;
    let password = insert(ada.id, "password_changed", json!({}), "2026-12-21 10:00:00+00", None).await?;
    let invitation = insert(
        ada.id,
        "team_invitation",
        json!({ "team_id": 42 }),
        "2026-12-22 10:00:00+00",
        None,
    )
    .await?;
    insert(
        ada.id,
        "welcome",
        json!({}),
        "2026-12-23 10:00:00+00",
        Some("2026-12-23 11:00:00+00"),
    )
    .await?;
    insert(
        grace.id,
        "team_invitation",
        json!({ "team_id": 99 }),
        "2026-12-24 10:00:00+00",
        None,
    )
    .await?;

    let response = app
        .get("/api/notifications")
        .acting_as(&ada)
        .header("accept-language", "en")
        .await;
    response.assert_ok();
    assert_eq!(response.json()["message"], "M_NOTIFICATIONS");
    assert_eq!(response.json()["data"]["unread_count"], 3);

    let items = list_items(response.json());
    assert_eq!(items.len(), 3);
    for item in &items {
        assert_item_keys(item);
    }

    assert_eq!(items[0]["id"], invitation);
    assert_eq!(items[0]["title"], "Team invitation");
    assert_eq!(items[0]["body"], "You have been invited to join a team.");
    assert_eq!(items[0]["url"], "/teams/42");
    assert_eq!(items[0]["created_at"], "December 22, 2026");

    assert_eq!(items[1]["id"], password);
    assert_eq!(items[1]["title"], "Your password was changed");
    assert_eq!(
        items[1]["body"],
        "If you didn't make this change, reset your password again right away and contact support."
    );
    assert_eq!(items[1]["url"], "/settings/password");
    assert_eq!(items[1]["created_at"], "December 21, 2026");

    assert_eq!(items[2]["id"], welcome);
    assert_eq!(items[2]["title"], "Welcome aboard");
    assert_eq!(
        items[2]["body"],
        "Your email address is verified and your account is ready to use."
    );
    assert_eq!(items[2]["url"], "/dashboard");
    assert_eq!(items[2]["created_at"], "December 20, 2026");

    // The bell's shared prop follows the same count.
    app.get(dashboard_of(&ada).await?)
        .acting_as(&ada)
        .await
        .assert_inertia()
        .equals("unread_count", 3);

    Ok(())
}

#[laravel::test]
async fn the_list_is_capped_at_50_while_the_count_is_exact(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let mut ids = Vec::new();

    for minute in 0..60 {
        let created_at = format!("2026-12-22 10:{minute:02}:00+00");
        ids.push(insert(ada.id, "welcome", json!({}), &created_at, None).await?);
    }

    let response = app.get("/api/notifications").acting_as(&ada).await;
    response.assert_ok();
    let items = list_items(response.json());
    assert_eq!(response.json()["data"]["unread_count"], 60);
    assert_eq!(items.len(), 50);
    assert_eq!(items[0]["id"], ids[59]);
    assert_eq!(items[49]["id"], ids[10]);

    Ok(())
}

#[laravel::test]
async fn guests_cannot_read_or_change_notifications(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let id = insert(ada.id, "welcome", json!({}), "2026-12-22 10:00:00+00", None).await?;

    app.get("/api/notifications")
        .await
        .assert_status(401)
        .assert_json(json!({
            "success": false, "message": "E_UNAUTHENTICATED", "status": 401,
        }));
    app.post(format!("/api/notifications/{id}/read"))
        .await
        .assert_status(401)
        .assert_json(json!({ "success": false, "message": "E_UNAUTHENTICATED", "status": 401 }));
    app.post("/api/notifications/read-all")
        .await
        .assert_status(401)
        .assert_json(json!({ "success": false, "message": "E_UNAUTHENTICATED", "status": 401 }));

    app.get("/login").await.assert_inertia().equals("unread_count", 0);

    let row = InboxNotification::find_or_fail(id).await?;
    assert!(row.read_at.is_none());
    assert_eq!(InboxNotification::unread_count(ada.id).await?, 1);

    Ok(())
}

#[laravel::test]
async fn marking_one_notification_as_read_is_idempotent(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let grace = User::factory().create().await?;

    let first = insert(ada.id, "welcome", json!({}), "2026-12-20 10:00:00+00", None).await?;
    let second = insert(ada.id, "password_changed", json!({}), "2026-12-21 10:00:00+00", None).await?;
    let other = insert(grace.id, "welcome", json!({}), "2026-12-22 10:00:00+00", None).await?;

    app.post(format!("/api/notifications/{second}/read"))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_NOTIFICATION_READ",
            "data": { "unread_count": 1 },
        }));

    let marked = InboxNotification::find_or_fail(second).await?;
    let read_at = marked.read_at.expect("read_at is set");
    assert!(InboxNotification::find_or_fail(first).await?.read_at.is_none());
    assert!(InboxNotification::find_or_fail(other).await?.read_at.is_none());

    // A second call keeps the first read time and the count.
    app.post(format!("/api/notifications/{second}/read"))
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_NOTIFICATION_READ",
            "data": { "unread_count": 1 },
        }));
    assert_eq!(InboxNotification::find_or_fail(second).await?.read_at, Some(read_at));

    Ok(())
}

#[laravel::test]
async fn a_notification_link_points_to_its_target(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;

    insert(ada.id, "welcome", json!({}), "2026-12-20 10:00:00+00", None).await?;
    insert(ada.id, "password_changed", json!({}), "2026-12-21 10:00:00+00", None).await?;
    insert(
        ada.id,
        "team_invitation",
        json!({ "team_id": 42 }),
        "2026-12-22 10:00:00+00",
        None,
    )
    .await?;
    insert(
        ada.id,
        "team_invitation",
        json!({ "team_id": 99 }),
        "2026-12-23 10:00:00+00",
        None,
    )
    .await?;

    let response = app.get("/api/notifications").acting_as(&ada).await;
    response.assert_ok();
    let items = list_items(response.json());
    assert_eq!(
        urls_of(&items),
        ["/teams/99", "/teams/42", "/settings/password", "/dashboard"]
    );

    Ok(())
}

#[laravel::test]
async fn a_user_cannot_mark_another_users_notification_as_read(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let grace = User::factory().create().await?;

    let own = insert(ada.id, "welcome", json!({}), "2026-12-20 10:00:00+00", None).await?;
    let other = insert(grace.id, "welcome", json!({}), "2026-12-21 10:00:00+00", None).await?;

    app.post(format!("/api/notifications/{other}/read"))
        .acting_as(&ada)
        .await
        .assert_status(404)
        .assert_json(json!({ "success": false, "message": "E_NOT_FOUND", "status": 404 }));
    assert!(InboxNotification::find_or_fail(other).await?.read_at.is_none());
    assert_eq!(InboxNotification::unread_count(ada.id).await?, 1);

    app.post("/api/notifications/not-a-number/read")
        .acting_as(&ada)
        .await
        .assert_status(404)
        .assert_json(json!({ "success": false, "message": "E_NOT_FOUND", "status": 404 }));
    assert!(InboxNotification::find_or_fail(own).await?.read_at.is_none());

    Ok(())
}

#[laravel::test]
async fn marking_all_notifications_as_read_only_touches_the_reader(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let grace = User::factory().create().await?;

    let first = insert(ada.id, "welcome", json!({}), "2026-12-20 10:00:00+00", None).await?;
    let second = insert(ada.id, "password_changed", json!({}), "2026-12-21 10:00:00+00", None).await?;
    let other = insert(grace.id, "welcome", json!({}), "2026-12-22 10:00:00+00", None).await?;

    app.post("/api/notifications/read-all")
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_NOTIFICATIONS_READ_ALL",
            "data": { "unread_count": 0 },
        }));

    let first_read_at = InboxNotification::find_or_fail(first).await?.read_at;
    let second_read_at = InboxNotification::find_or_fail(second).await?.read_at;
    assert!(first_read_at.is_some());
    assert!(second_read_at.is_some());
    assert!(InboxNotification::find_or_fail(other).await?.read_at.is_none());

    app.get("/api/notifications").acting_as(&ada).await.assert_json(json!({
        "success": true,
        "message": "M_NOTIFICATIONS",
        "data": { "notifications": [], "unread_count": 0 },
    }));

    // Calling read-all again does not change any stored read time.
    app.post("/api/notifications/read-all")
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_NOTIFICATIONS_READ_ALL",
            "data": { "unread_count": 0 },
        }));
    assert_eq!(InboxNotification::find_or_fail(first).await?.read_at, first_read_at);
    assert_eq!(InboxNotification::find_or_fail(second).await?.read_at, second_read_at);

    Ok(())
}

#[laravel::test]
async fn one_notification_definition_sends_mail_and_an_inbox_entry(app: Application) -> laravel::Result<()> {
    // (a) Verifying the email sends WelcomeNotice on both Mail and Inbox, through one definition.
    let ada = User::factory().unverified().create().await?;
    let mail = mail::fake();
    let notifications = notification::fake();

    app.post("/verify-email").acting_as(&ada).await.assert_redirect();
    let link = mail.queued::<VerifyYourEmail>()[0].mailable().url.clone();
    app.get(&link).acting_as(&ada).await.assert_redirect();

    let sent = notifications.sent::<WelcomeNotice>();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].mail().unwrap().subject(), "Welcome aboard");
    assert_eq!(sent[0].message::<Inbox>(), Some(&InboxMessage::Welcome {}));

    drop(notifications);
    drop(mail);

    // (b) The same definition queues a Welcome email and one inbox row with no stored text.
    let ada = User::factory().create().await?;
    let mail = mail::fake();
    notification::to(&ada)
        .queue(WelcomeNotice {
            first_name: ada.first_name.clone(),
            dashboard_url: "https://app.example.test/dashboard".to_owned(),
        })
        .on_connection("sync")
        .await?;

    let columns = db::query!(
        "SELECT column_name FROM information_schema.columns \
         WHERE table_schema = current_schema() AND table_name = 'notifications' ORDER BY ordinal_position"
    )
    .select_as::<String>()
    .await?;
    assert_eq!(
        columns,
        ["id", "user_id", "type", "data", "read_at", "created_at", "updated_at"]
    );

    let rows = InboxNotification::query()
        .filter(InboxNotification::user_id.eq(ada.id))
        .get()
        .await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, "welcome");
    assert_eq!(rows[0].data, json!({}));
    assert!(rows[0].read_at.is_none());

    let welcome = &mail.queued::<Welcome>()[0];
    assert_eq!(welcome.subject(), "Welcome aboard");
    assert!(welcome.has_to(&ada.email));
    assert!(welcome.html().unwrap().contains("https://app.example.test/dashboard"));
    assert!(welcome.text().unwrap().contains("https://app.example.test/dashboard"));

    // (c) Inbox-only definitions store structured data and render their own link.
    notification::to(&ada)
        .queue(TeamInvited { team_id: 42 })
        .on_connection("sync")
        .await?;
    notification::to(&ada)
        .queue(TeamInvited { team_id: 99 })
        .on_connection("sync")
        .await?;
    notification::to(&ada)
        .queue(PasswordChangedNotice)
        .on_connection("sync")
        .await?;

    let rows = InboxNotification::query()
        .filter(InboxNotification::user_id.eq(ada.id))
        .order_by(InboxNotification::id.asc())
        .get()
        .await?;
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[1].kind, "team_invitation");
    assert_eq!(rows[1].data, json!({ "team_id": 42 }));
    assert_eq!(rows[2].kind, "team_invitation");
    assert_eq!(rows[2].data, json!({ "team_id": 99 }));
    assert_eq!(rows[3].kind, "password_changed");
    assert_eq!(rows[3].data, json!({}));

    let response = app.get("/api/notifications").acting_as(&ada).await;
    response.assert_ok();
    let items = list_items(response.json());
    assert_eq!(
        urls_of(&items),
        ["/settings/password", "/teams/99", "/teams/42", "/dashboard"]
    );

    Ok(())
}

#[laravel::test]
async fn mark_read_endpoints_share_their_limit(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let grace = User::factory().create().await?;
    let id = insert(ada.id, "welcome", json!({}), "2026-12-22 10:00:00+00", None).await?;

    for _ in 0..30 {
        app.post(format!("/api/notifications/{id}/read"))
            .acting_as(&ada)
            .await
            .assert_ok();
        app.post("/api/notifications/read-all")
            .acting_as(&ada)
            .await
            .assert_ok();
    }

    app.post(format!("/api/notifications/{id}/read"))
        .acting_as(&ada)
        .await
        .assert_status(429)
        .assert_json(json!({ "success": false, "message": "E_TOO_MANY_REQUESTS", "status": 429 }));
    app.post("/api/notifications/read-all")
        .acting_as(&ada)
        .await
        .assert_status(429);
    app.get("/api/notifications").acting_as(&ada).await.assert_ok();
    app.post("/api/notifications/read-all")
        .acting_as(&grace)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn unknown_notification_types_are_ignored(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    insert(ada.id, "future_kind", json!({}), "2026-12-20 10:00:00+00", None).await?;
    let known = insert(ada.id, "welcome", json!({}), "2026-12-22 10:00:00+00", None).await?;

    let response = app.get("/api/notifications").acting_as(&ada).await;
    response.assert_ok();
    let items = list_items(response.json());
    assert_eq!(response.json()["data"]["unread_count"], 1);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], known);
    assert_eq!(items[0]["title"], "Welcome aboard");

    Ok(())
}

#[laravel::test]
async fn non_object_data_is_ignored_in_the_list_and_count(app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    insert(
        ada.id,
        "welcome",
        json!("not an object"),
        "2026-12-21 10:00:00+00",
        None,
    )
    .await?;
    let known = insert(ada.id, "welcome", json!({}), "2026-12-22 10:00:00+00", None).await?;

    let response = app.get("/api/notifications").acting_as(&ada).await;
    response.assert_ok();
    let items = list_items(response.json());
    assert_eq!(response.json()["data"]["unread_count"], 1);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], known);
    assert_eq!(items[0]["title"], "Welcome aboard");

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
