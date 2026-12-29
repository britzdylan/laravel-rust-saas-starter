use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;

use crate::models::{NotificationPreferences, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateNotificationPreferences {
    #[serde(default)]
    pub marketing: bool,
    #[serde(default)]
    pub product_updates: bool,
    #[serde(default)]
    pub onboarding: bool,
}

pub async fn edit(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    head::merge(Head::new().title(lang::get!("Notifications")));

    let preferences = NotificationPreferences::for_user(user.id).await?.unwrap_or_default();

    Ok(inertia::render("settings/Notifications", props! { preferences }))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<UpdateNotificationPreferences>,
) -> laravel::Result<Redirect> {
    NotificationPreferences::save_for(user.id, form.marketing, form.product_updates, form.onboarding).await?;

    Ok(redirect!(edit).with("status", lang::get!("Your notification preferences have been saved.")))
}
