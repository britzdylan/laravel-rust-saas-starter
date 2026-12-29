use laravel::auth::events::{EmailVerified, PasswordReset, PasswordUpdated};
use laravel::event::{Event, listener};
use laravel::mail;
use laravel::notification;
use laravel::prelude::*;

use crate::http::handlers::dashboard;
use crate::mail::{PasswordChanged, email_url};
use crate::models::User;
use crate::notifications::welcome::{PasswordChangedNotice, WelcomeNotice};
use crate::notifications::{NotificationKind, queue_if_allowed};

#[listener]
pub async fn send_welcome_email(event: Event<EmailVerified<User>>) -> laravel::Result<()> {
    let dashboard_url = email_url(&route!(dashboard::show)?)?;

    queue_if_allowed(&event.user, NotificationKind::Onboarding, async || {
        notification::to(&event.user)
            .queue(WelcomeNotice {
                first_name: event.user.first_name.clone(),
                dashboard_url,
            })
            .await
    })
    .await
}

#[listener]
pub async fn send_password_changed_email(event: Event<PasswordReset<User>>) -> laravel::Result<()> {
    queue_password_changed(&event.user).await
}

#[listener]
pub async fn send_password_changed_email_on_update(event: Event<PasswordUpdated<User>>) -> laravel::Result<()> {
    queue_password_changed(&event.user).await
}

async fn queue_password_changed(user: &User) -> laravel::Result<()> {
    let changed = PasswordChanged {
        first_name: user.first_name.clone(),
    };

    queue_if_allowed(user, NotificationKind::Always, async || {
        mail::to(user).queue(changed).await
    })
    .await?;

    notification::to(user).queue(PasswordChangedNotice).await
}
