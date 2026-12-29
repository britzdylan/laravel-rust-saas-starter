use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::codes;
use crate::http::envelope::{self, Envelope};
use crate::models::{InboxNotification, User};
use crate::notifications::inbox;

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Envelope<inbox::NotificationInbox>> {
    let inbox = inbox::inbox_for(&user).await?;

    Ok(Envelope::ok(codes::M_NOTIFICATIONS, inbox))
}

pub async fn mark_read(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Envelope<Value>> {
    let mut notification: InboxNotification = request.model("notification").await?;

    if notification.user_id != user.id {
        return Err(envelope::fail(404, codes::E_NOT_FOUND));
    }

    if notification.read_at.is_none() {
        update!(notification {
            read_at: Some(laravel::now())
        })
        .await?;
    }

    let unread_count = InboxNotification::unread_count(user.id).await?;

    Ok(Envelope::ok(
        codes::M_NOTIFICATION_READ,
        json!({ "unread_count": unread_count }),
    ))
}

pub async fn mark_all_read(Authenticated(user): Authenticated<User>) -> laravel::Result<Envelope<Value>> {
    let now = laravel::now();
    let user_id = user.id;

    db::query!(
        "UPDATE notifications SET read_at = {now}, updated_at = {now} \
         WHERE user_id = {user_id} AND read_at IS NULL"
    )
    .update()
    .await?;

    Ok(Envelope::ok(
        codes::M_NOTIFICATIONS_READ_ALL,
        json!({ "unread_count": 0 }),
    ))
}
