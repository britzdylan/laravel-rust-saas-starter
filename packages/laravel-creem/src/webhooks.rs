use std::fmt::Write as _;

use hmac::{Hmac, KeyInit, Mac};
use laravel::config::Section;
use laravel::http::{Next, Request, Response, middleware};
use sha2::Sha256;

use crate::{CreemConfig, CreemError};

/// Signs `body` with `secret` using HMAC-SHA256 and returns 64 lowercase hex characters.
pub fn sign_creem_webhook(secret: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
    mac.update(body);
    let digest = mac.finalize().into_bytes();

    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Verifies the `creem-signature` header of a Creem webhook request.
#[middleware]
pub async fn verify_creem_webhook(
    config: Section<CreemConfig>,
    mut request: Request,
    next: Next,
    profile: &'static str,
) -> laravel::Result<Response> {
    let secret = config
        .profiles
        .get(profile)
        .and_then(|profile| profile.webhook_secret.as_deref())
        .map(str::trim)
        .filter(|secret| !secret.is_empty())
        .ok_or_else(|| CreemError::MissingWebhookSecret(profile.to_owned()))?;

    let Some(signature) = request
        .header("creem-signature")
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
    else {
        return Err(laravel::abort(401));
    };

    request.load_input().await?;
    let body = request.content().ok_or_else(|| laravel::abort(400))?;

    let Some(expected) = decode_lowercase_hex(&signature) else {
        return Err(laravel::abort(403));
    };

    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
    mac.update(body);
    mac.verify_slice(&expected).map_err(|_| laravel::abort(403))?;

    Ok(next.run(request).await)
}

fn decode_lowercase_hex(value: &str) -> Option<[u8; 32]> {
    let bytes = value.as_bytes();

    if bytes.len() != 64 {
        return None;
    }

    let mut decoded = [0u8; 32];
    for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        decoded[index] = (high << 4) | low;
    }

    Some(decoded)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}
