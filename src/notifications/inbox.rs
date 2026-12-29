use laravel::lang;
use laravel::mail::Address;
use laravel::model::create;
use laravel::notification::{self, Receives, ReceivesMail};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::models::{InboxNotification, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inbox;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum InboxMessage {
    Welcome {},
    PasswordChanged {},
    TeamInvitation { team_id: u64 },
}

#[notification::channel(name = "inbox")]
impl Inbox {
    async fn send(user_id: u64, message: InboxMessage) -> laravel::Result<()> {
        let value = serde_json::to_value(&message)?;
        let kind = value["type"].as_str().unwrap_or_default().to_owned();
        let data = value["data"].clone();

        create!(InboxNotification {
            user_id,
            kind,
            data,
            read_at: None::<Timestamp>,
        })
        .await?;

        Ok(())
    }
}

impl Receives<Inbox> for User {
    fn route(&self) -> Option<u64> {
        Some(self.id)
    }

    fn preferred_locale(&self) -> Option<String> {
        Some(preferred_locale(self))
    }
}

impl ReceivesMail for User {
    fn mail_address(&self) -> Option<Address> {
        Some(Address::from(self))
    }

    fn preferred_locale(&self) -> Option<String> {
        Some(preferred_locale(self))
    }
}

#[derive(Serialize)]
pub struct InboxNotificationView {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub url: String,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct NotificationInbox {
    pub notifications: Vec<InboxNotificationView>,
    pub unread_count: u64,
}

pub(crate) fn message(notification: &InboxNotification) -> Option<InboxMessage> {
    serde_json::from_value(json!({
        "type": notification.kind,
        "data": notification.data,
    }))
    .ok()
}

pub fn render(notification: &InboxNotification) -> Option<InboxNotificationView> {
    let (title, body, url) = match message(notification)? {
        InboxMessage::Welcome {} => (
            lang::get!("Welcome aboard"),
            lang::get!("Your email address is verified and your account is ready to use."),
            "/dashboard".to_owned(),
        ),
        InboxMessage::PasswordChanged {} => (
            lang::get!("Your password was changed"),
            lang::get!("If you didn't make this change, reset your password again right away and contact support."),
            "/settings/password".to_owned(),
        ),
        InboxMessage::TeamInvitation { team_id } => (
            lang::get!("Team invitation"),
            lang::get!("You have been invited to join a team."),
            format!("/teams/{team_id}"),
        ),
    };

    Some(InboxNotificationView {
        id: notification.id,
        title,
        body,
        url,
        created_at: crate::lang::date(notification.created_at),
    })
}

pub async fn inbox_for(user: &User) -> laravel::Result<NotificationInbox> {
    let rows = InboxNotification::unread_newest(user.id, 50).await?;
    let unread_count = InboxNotification::unread_count(user.id).await?;

    Ok(NotificationInbox {
        notifications: rows.iter().filter_map(render).collect(),
        unread_count,
    })
}

fn preferred_locale(user: &User) -> String {
    user.locale
        .clone()
        .unwrap_or_else(|| laravel::config().app.locale.clone())
}
