use laravel::hash;
use laravel::lang;
use laravel::mail::{self, Address};
use laravel::prelude::*;
use laravel::str;
use laravel::time::Timestamp;

use crate::config::mail::MailLinks;
use crate::http::handlers::invitation_responses;
use crate::mail::{TeamInvitation, email_url};

pub struct NewInvitation {
    pub token: String,
    pub token_hash: String,
    pub expires_at: Timestamp,
}

pub async fn new_invitation() -> laravel::Result<NewInvitation> {
    let token = str::random(64);
    let token_hash = hash::make(&token).await?.into_string();
    let days = i64::try_from(laravel::config().section::<MailLinks>().invitation_days).unwrap_or(i64::MAX);
    let expires_at = laravel::now().plus(days.days()).timestamp();

    Ok(NewInvitation {
        token,
        token_hash,
        expires_at,
    })
}

pub async fn send_email(invitation_id: u64, team_name: &str, email: &str, token: &str) -> laravel::Result<()> {
    let url = email_url(&route!(invitation_responses::show, invitation_id, token)?)?;
    let address = Address::new(email).with_locale(lang::locale());

    mail::to(address)
        .queue(TeamInvitation::new(team_name.to_owned(), url))
        .await
}
