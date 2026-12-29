use laravel::auth::events::{EmailVerified, PasswordReset, PasswordUpdated};
use laravel::event::{Event, listener};
use laravel::mail;
use laravel::prelude::*;

use crate::http::handlers::dashboard;
use crate::mail::{PasswordChanged, Welcome, email_url};
use crate::models::User;
use crate::notifications::{NotificationKind, queue_if_allowed};

#[listener]
pub async fn send_welcome_email(event: Event<EmailVerified<User>>) -> laravel::Result<()> {
    let dashboard_url = email_url(&route!(dashboard::show)?)?;

    let welcome = Welcome {
        first_name: event.user.first_name.clone(),
        dashboard_url,
    };

    queue_if_allowed(&event.user, NotificationKind::Onboarding, async || {
        mail::to(&event.user).queue(welcome).await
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
    .await
}
