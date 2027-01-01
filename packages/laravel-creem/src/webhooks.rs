use std::collections::BTreeMap;
use std::fmt::Write as _;

use hmac::{Hmac, KeyInit, Mac};
use laravel::config::Section;
use laravel::http::{IntoResponse, Json, Next, Request, Response, StatusCode, middleware};
use serde_json::{Value, json};
use sha2::Sha256;

use crate::events::{
    CheckoutCompleted, CreemEvent, DisputeCreated, GrantAccess, PaymentFailed, RefundCreated, RevokeAccess,
    SubscriptionActive, SubscriptionCanceled, SubscriptionCreated, SubscriptionExpired, SubscriptionPaid,
    SubscriptionPastDue, SubscriptionPaused, SubscriptionScheduledCancel, SubscriptionTrialing, SubscriptionUnpaid,
    SubscriptionUpdate,
};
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

/// Accepts a signed Creem webhook and dispatches its event.
///
/// Creem can send the same event more than one time, and a manual resend has a new `id`. The
/// first payment of a subscription can send [`GrantAccess`] twice (after `checkout.completed` and
/// after `subscription.paid`), so a listener must give the same result each time. Creem waits a
/// maximum of 15 seconds, so use a queued listener for slow work.
pub async fn webhook(request: Request) -> laravel::Result<Response> {
    let payload = request.json::<Value>()?;

    let Some(object) = payload.as_object() else {
        return Ok(missing_event_type());
    };

    let Some(event_type) = object
        .get("eventType")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
    else {
        return Ok(missing_event_type());
    };

    let event_id = object
        .get("id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            object
                .get("object")
                .and_then(|object| object.get("id"))
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
        })
        .unwrap_or("evt_unknown")
        .to_owned();

    let created_at = object
        .get("created_at")
        .and_then(Value::as_i64)
        .unwrap_or_else(|| laravel::now().timestamp().as_millisecond());

    let event_object = object
        .get("object")
        .filter(|value| !value.is_null())
        .cloned()
        .unwrap_or_else(|| json!({}));

    let event = CreemEvent {
        event_id,
        event_type: event_type.clone(),
        created_at,
        object: event_object,
        payload: payload.clone(),
    };

    let access = match event_type.as_str() {
        "checkout.completed" => {
            CheckoutCompleted(event.clone()).dispatch().await?;
            Some(Access::Grant)
        }
        "dispute.created" => {
            DisputeCreated(event.clone()).dispatch().await?;
            None
        }
        "refund.created" => {
            RefundCreated(event.clone()).dispatch().await?;
            None
        }
        "subscription.created" => {
            SubscriptionCreated(event.clone()).dispatch().await?;
            None
        }
        "subscription.active" => {
            SubscriptionActive(event.clone()).dispatch().await?;
            None
        }
        "subscription.paid" => {
            SubscriptionPaid(event.clone()).dispatch().await?;
            Some(Access::Grant)
        }
        "subscription.canceled" => {
            SubscriptionCanceled(event.clone()).dispatch().await?;
            Some(Access::Revoke)
        }
        "subscription.expired" => {
            SubscriptionExpired(event.clone()).dispatch().await?;
            Some(Access::Revoke)
        }
        "subscription.past_due" => {
            SubscriptionPastDue(event.clone()).dispatch().await?;
            None
        }
        "subscription.unpaid" => {
            SubscriptionUnpaid(event.clone()).dispatch().await?;
            None
        }
        "subscription.paused" => {
            SubscriptionPaused(event.clone()).dispatch().await?;
            None
        }
        "subscription.trialing" => {
            SubscriptionTrialing(event.clone()).dispatch().await?;
            None
        }
        "subscription.scheduled_cancel" => {
            SubscriptionScheduledCancel(event.clone()).dispatch().await?;
            None
        }
        "subscription.update" | "subscription.updated" => {
            SubscriptionUpdate(event.clone()).dispatch().await?;
            None
        }
        "payment.failed" => {
            PaymentFailed(event.clone()).dispatch().await?;
            None
        }
        _ => {
            tracing::info!(
                event_type = %event.event_type,
                event_id = %event.event_id,
                "Unhandled Creem webhook event"
            );

            return Ok(processed());
        }
    };

    match access {
        Some(Access::Grant) => {
            let (customer, metadata) = access_fields(&payload);
            GrantAccess {
                event_id: event.event_id.clone(),
                event_type: event.event_type.clone(),
                created_at: event.created_at,
                customer,
                metadata,
                payload: event.payload.clone(),
            }
            .dispatch()
            .await?;
        }
        Some(Access::Revoke) => {
            let (customer, metadata) = access_fields(&payload);
            RevokeAccess {
                event_id: event.event_id.clone(),
                event_type: event.event_type.clone(),
                created_at: event.created_at,
                customer,
                metadata,
                payload: event.payload.clone(),
            }
            .dispatch()
            .await?;
        }
        None => {}
    }

    Ok(processed())
}

enum Access {
    Grant,
    Revoke,
}

fn processed() -> Response {
    Json(json!({ "message": "Webhook processed" })).into_response()
}

fn missing_event_type() -> Response {
    Json(json!({ "message": "Event type missing" }))
        .into_response()
        .with_status(StatusCode::BAD_REQUEST)
}

fn access_fields(payload: &Value) -> (Option<Value>, BTreeMap<String, Value>) {
    let object = payload.get("object").and_then(Value::as_object);
    let customer = object
        .and_then(|object| object.get("customer"))
        .filter(|value| !value.is_null())
        .cloned();
    let metadata = object
        .and_then(|object| object.get("metadata"))
        .and_then(Value::as_object)
        .map(|map| map.iter().map(|(key, value)| (key.clone(), value.clone())).collect())
        .unwrap_or_default();

    (customer, metadata)
}
