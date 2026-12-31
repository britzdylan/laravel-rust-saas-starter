use std::fmt::Write as _;

use hmac::{Hmac, KeyInit, Mac};
use laravel::mail::Mailable;
use sha2::Sha256;

use crate::config::mail::MailLinks;

/// Replaces the scheme, host, and port of a generated URL with the origin of `APP_URL`,
/// preserving the path, query string, and fragment.
pub fn email_url(generated: &str) -> laravel::Result<String> {
    let app_url = &laravel::config().app.url;
    let (app_origin, _) = split_origin(app_url)?;
    let (_, gen_end) = split_origin(generated)?;

    Ok(format!("{app_origin}{}", &generated[gen_end..]))
}

/// Rewrites a framework-signed URL to `APP_URL` and re-signs it with `APP_KEY` for `APP_URL`.
///
/// `laravel-rust` 0.7.0 includes the request's scheme, host, and port in its HMAC-SHA256
/// signature and does not publicly expose `sign_path`, `crypt::hmac`, or `Context::of_application`.
pub(crate) fn email_signed_url(generated: &str) -> laravel::Result<String> {
    let config = laravel::config();
    let app = &config.app;
    let key = app.key.as_deref().filter(|key| !key.is_empty()).ok_or_else(|| {
        laravel::Error::msg("URLs can't be signed without an `APP_KEY`: run `cargo run -- key:generate`")
    })?;

    let (app_origin, _) = split_origin(&app.url)?;
    let (_, gen_end) = split_origin(generated)?;
    let rest = &generated[gen_end..];

    let (before_fragment, fragment) = match rest.split_once('#') {
        Some((before, frag)) => (before, Some(frag)),
        None => (rest, None),
    };
    let (path, query) = match before_fragment.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (before_fragment, None),
    };

    let unsigned: Vec<&str> = query
        .into_iter()
        .flat_map(|q| q.split('&'))
        .filter(|part| {
            let name = part.split_once('=').map_or(*part, |(name, _)| name);
            name != "signature"
        })
        .collect();
    let unsigned_query = unsigned.join("&");

    let payload = signed_payload(
        app_origin,
        path,
        (!unsigned_query.is_empty()).then_some(&unsigned_query),
    );
    let signature = hmac_sha256_hex(key.as_bytes(), payload.as_bytes());

    let mut result = if unsigned_query.is_empty() {
        format!("{app_origin}{path}?signature={signature}")
    } else {
        format!("{app_origin}{path}?{unsigned_query}&signature={signature}")
    };
    if let Some(fragment) = fragment {
        result.push('#');
        result.push_str(fragment);
    }

    Ok(result)
}

fn split_origin(url: &str) -> laravel::Result<(&str, usize)> {
    let Some(scheme_end) = url.find("://") else {
        return Err(laravel::Error::msg("URL is missing a scheme"));
    };
    if scheme_end == 0 {
        return Err(laravel::Error::msg("URL is missing a scheme"));
    }

    let authority_start = scheme_end + 3;
    let rest = &url[authority_start..];
    let authority_len = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if authority_len == 0 {
        return Err(laravel::Error::msg("URL is missing a host"));
    }

    let origin_end = authority_start + authority_len;
    Ok((&url[..origin_end], origin_end))
}

/// Matches `laravel-rust-http`'s `routing::signed::payload` normalization.
fn signed_payload(origin: &str, path: &str, query: Option<&str>) -> String {
    let origin = origin.to_ascii_lowercase();
    let origin = origin
        .strip_suffix(":80")
        .filter(|origin| origin.starts_with("http://"))
        .or_else(|| {
            origin
                .strip_suffix(":443")
                .filter(|origin| origin.starts_with("https://"))
        })
        .unwrap_or(&origin);

    let url = format!("{origin}{path}");
    let mut payload = url.trim_end_matches('/').to_owned();

    if let Some(query) = query.filter(|query| !query.is_empty()) {
        payload.push('?');
        payload.push_str(query);
    }

    payload
}

/// HMAC-SHA256 encoded as lowercase hex.
fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts keys of any length");
    mac.update(message);
    let digest = mac.finalize().into_bytes();

    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// The texts are in the views and in each subject, in the language of the email.
#[derive(Mailable)]
#[mail(subject = "Welcome aboard")]
pub struct Welcome {
    pub first_name: String,
    pub dashboard_url: String,
}

#[derive(Mailable)]
#[mail(subject = "Verify your email address", view = "mail.verify")]
pub struct VerifyYourEmail {
    pub url: String,
    pub minutes: u64,
}

impl VerifyYourEmail {
    pub fn new(url: String) -> Self {
        let minutes = laravel::config().section::<MailLinks>().verification_minutes;

        Self { url, minutes }
    }
}

#[derive(Mailable)]
#[mail(subject = "Reset your password", view = "mail.reset")]
pub struct ResetYourPassword {
    pub url: String,
    pub token: String,
    pub minutes: u64,
}

impl ResetYourPassword {
    pub fn new(url: String, token: String) -> Self {
        let minutes = laravel::config().section::<MailLinks>().reset_minutes;

        Self { url, token, minutes }
    }
}

#[derive(Mailable)]
#[mail(subject = "Your password was changed")]
pub struct PasswordChanged {
    pub first_name: String,
}

#[derive(Mailable)]
#[mail(subject = "Your account has been deleted")]
pub struct AccountDeleted {
    pub first_name: String,
}

#[derive(Mailable)]
#[mail(subject = "You're invited to join a team", view = "mail.team-invitation")]
pub struct TeamInvitation {
    pub team_name: String,
    pub url: String,
    pub days: u64,
}

impl TeamInvitation {
    pub fn new(team_name: String, url: String) -> Self {
        let days = laravel::config().section::<MailLinks>().invitation_days;

        Self { team_name, url, days }
    }
}

#[derive(Mailable)]
#[mail(subject = "Confirm your new email address", view = "mail.confirm-email-change")]
pub struct ConfirmEmailChange {
    pub url: String,
    pub minutes: u64,
}

impl ConfirmEmailChange {
    pub fn new(url: String) -> Self {
        let minutes = laravel::config().section::<MailLinks>().email_change_minutes;

        Self { url, minutes }
    }
}

#[derive(Mailable)]
#[mail(subject = "Email change requested", view = "mail.email-change-requested")]
pub struct EmailChangeRequested {
    pub first_name: String,
    pub new_email: String,
}

#[derive(Mailable)]
#[mail(subject = "Getting started", view = "mail.getting-started")]
pub struct GettingStarted {
    pub first_name: String,
    pub dashboard_url: String,
}

#[derive(Mailable)]
#[mail(subject = "Complete your profile", view = "mail.complete-profile")]
pub struct CompleteProfile {
    pub first_name: String,
    pub profile_url: String,
}

#[derive(Mailable)]
#[mail(subject = "Invite your team", view = "mail.invite-your-team")]
pub struct InviteYourTeam {
    pub first_name: String,
    pub team_name: String,
    pub settings_url: String,
}

#[derive(Mailable)]
#[mail(subject = "Your first week", view = "mail.onboarding-check-in")]
pub struct OnboardingCheckIn {
    pub first_name: String,
    pub dashboard_url: String,
}

#[derive(Mailable)]
#[mail(subject = "A webhook endpoint was turned off", view = "mail.webhook-disabled")]
pub struct WebhookDisabled {
    pub team_name: String,
    pub webhooks_url: String,
}
