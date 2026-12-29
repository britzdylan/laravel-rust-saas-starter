use laravel::prelude::*;
use laravel::validation::Sometimes;

use crate::http::codes;
use crate::http::envelope::Envelope;
use crate::models::{NotificationPreferences, User};

#[laravel::input]
#[validate(authenticated)]
pub struct PatchNotificationPreferences {
    pub marketing: Sometimes<bool>,
    pub product_updates: Sometimes<bool>,
    pub onboarding: Sometimes<bool>,
}

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Envelope<NotificationPreferences>> {
    let preferences = NotificationPreferences::for_user(user.id).await?.unwrap_or_default();

    Ok(Envelope::ok(codes::M_AUTH_NOTIFICATION_PREFERENCES, preferences))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<PatchNotificationPreferences>,
) -> laravel::Result<Envelope<NotificationPreferences>> {
    let current = NotificationPreferences::for_user(user.id).await?.unwrap_or_default();

    let preferences = NotificationPreferences::save_for(
        user.id,
        form.marketing.present().copied().unwrap_or(current.marketing),
        form.product_updates
            .present()
            .copied()
            .unwrap_or(current.product_updates),
        form.onboarding.present().copied().unwrap_or(current.onboarding),
    )
    .await?;

    Ok(Envelope::ok(codes::M_AUTH_UPDATE_NOTIFICATION_PREFERENCES, preferences))
}
