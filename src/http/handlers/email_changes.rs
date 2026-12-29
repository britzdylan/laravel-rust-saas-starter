use std::time::Duration;

use laravel::db;
use laravel::hash::{self, Password};
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::mail::{self, Address};
use laravel::model::update;
use laravel::prelude::*;
use laravel::str;
use laravel::url;
use laravel::validation::invalid;

use crate::config::mail::MailLinks;
use crate::events::auth::EmailChanged;
use crate::http::limits;
use crate::mail::{ConfirmEmailChange, EmailChangeRequested, email_signed_url};
use crate::models::User;
use crate::notifications::{NotificationKind, queue_if_allowed};

// Keep within bcrypt's 72-byte limit (laravel::hash::MAX_PASSWORD_BYTES).
const TOKEN_LENGTH: usize = 64;

fn confirmation_url(user_id: u64, token: &str) -> laravel::Result<String> {
    let minutes = laravel::config().section::<MailLinks>().email_change_minutes;
    let lifetime = Duration::from_secs(minutes.saturating_mul(60));

    email_signed_url(&url::temporary_signed_route(confirm, lifetime, (user_id, token))?)
}

#[laravel::input]
#[validate(authenticated)]
pub struct RequestEmailChange {
    #[transform(lowercase)]
    // Ignore the current user so submitting their own email reaches the handler's dedicated message.
    #[validate(required, email, max_length(254), unique(User::email, ignore = user))]
    pub email: String,
    #[validate(required, current_password)]
    pub current_password: Password,
}

pub async fn edit(Authenticated(user): Authenticated<User>) -> Page {
    head::merge(Head::new().title(lang::get!("Email")));

    inertia::render("settings/Email", props! { pending_email => user.pending_email })
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<RequestEmailChange>,
) -> laravel::Result<Redirect> {
    if form.email == user.email.to_lowercase() {
        invalid!(email => lang::get!("The new email address must be different from your current email address."));
    }

    limits::email_to(&form.email).await?;

    let token = str::random(TOKEN_LENGTH);
    let token_hash = hash::make(&token).await?.into_string();
    let confirmation_url = confirmation_url(user.id, &token)?;
    let locale = lang::locale();

    update!(user {
        pending_email: Some(form.email.clone()),
        pending_email_token: Some(token_hash),
    })
    .await?;

    let new_address = Address::new(&form.email)
        .with_name(user.full_name())
        .with_locale(locale.clone());
    let old_address = Address::new(&user.email)
        .with_name(user.full_name())
        .with_locale(locale);

    queue_if_allowed(&user, NotificationKind::Always, async || {
        mail::to(new_address)
            .queue(ConfirmEmailChange::new(confirmation_url))
            .await
    })
    .await?;
    queue_if_allowed(&user, NotificationKind::Always, async || {
        mail::to(old_address)
            .queue(EmailChangeRequested {
                first_name: user.first_name.clone(),
                new_email: form.email,
            })
            .await
    })
    .await?;

    Ok(redirect!(edit).with(
        "status",
        lang::get!("We sent a confirmation link to your new email address."),
    ))
}

pub async fn resend(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    let Some(pending_email) = user.pending_email.clone() else {
        return Ok(redirect!(edit));
    };

    limits::email_to(&pending_email).await?;

    let token = str::random(TOKEN_LENGTH);
    let token_hash = hash::make(&token).await?.into_string();

    let updated = update!(User::query()
        .filter(User::id.eq(user.id))
        .filter(User::pending_email.eq(&pending_email)) {
        pending_email_token: Some(token_hash),
    })
    .await?;

    if updated != 1 {
        return Ok(redirect!(edit));
    }

    let confirmation_url = confirmation_url(user.id, &token)?;
    let new_address = Address::new(&pending_email)
        .with_name(user.full_name())
        .with_locale(lang::locale());

    queue_if_allowed(&user, NotificationKind::Always, async || {
        mail::to(new_address)
            .queue(ConfirmEmailChange::new(confirmation_url))
            .await
    })
    .await?;

    Ok(redirect!(edit).with(
        "status",
        lang::get!("We sent a new confirmation link to your new email address."),
    ))
}

pub async fn destroy(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    if user.pending_email.is_none() {
        return Ok(redirect!(edit));
    }

    update!(user {
        pending_email: None::<String>,
        pending_email_token: None::<String>,
    })
    .await?;

    Ok(redirect!(edit).with("status", lang::get!("Your email change request has been cancelled.")))
}

pub async fn confirm(
    Authenticated(user): Authenticated<User>,
    Params((id, token)): Params<(u64, String)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let pending = if request.has_valid_signature() && id == user.id {
        user.pending_email.clone().zip(user.pending_email_token.clone())
    } else {
        None
    };

    let Some((new_email, stored_hash)) = pending else {
        return Ok(redirect!(edit).with(
            "status",
            lang::get!("That email change link has expired or is invalid. Please request a new one."),
        ));
    };

    if !hash::check(&token, &stored_hash).await {
        return Ok(redirect!(edit).with(
            "status",
            lang::get!("That email change link has expired or is invalid. Please request a new one."),
        ));
    }

    let result = update!(User::query()
        .filter(User::id.eq(user.id))
        .filter(User::pending_email.eq(&new_email))
        .filter(User::pending_email_token.eq(&stored_hash)) {
        email: &new_email,
        email_verified_at: Some(laravel::now()),
        pending_email: None::<String>,
        pending_email_token: None::<String>,
    })
    .await;

    let updated = match result {
        Ok(updated) => updated,
        Err(error) if db::is_unique_violation(&error) => {
            let cleared = update!(User::query()
                .filter(User::id.eq(user.id))
                .filter(User::pending_email.eq(&new_email))
                .filter(User::pending_email_token.eq(&stored_hash)) {
                pending_email: None::<String>,
                pending_email_token: None::<String>,
            })
            .await?;

            let status = if cleared == 1 {
                lang::get!("That email address is already taken. Please request a different one.")
            } else {
                lang::get!("That email change link has expired or is invalid. Please request a new one.")
            };

            return Ok(redirect!(edit).with("status", status));
        }
        Err(error) => return Err(error),
    };

    if updated != 1 {
        return Ok(redirect!(edit).with(
            "status",
            lang::get!("That email change link has expired or is invalid. Please request a new one."),
        ));
    }

    EmailChanged {
        user_id: user.id,
        old_email: user.email,
        new_email,
    }
    .dispatch()
    .await?;

    Ok(redirect!(edit).with("status", lang::get!("Your email address has been changed.")))
}
