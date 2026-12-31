use std::fmt::Write as _;

use hmac::{Hmac, KeyInit, Mac};
use laravel::db;
use laravel::lang;
use laravel::mail;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;
use sha2::Sha256;

use crate::http::handlers::webhook_endpoints;
use crate::jobs::DeliverWebhook;
use crate::mail::{WebhookDisabled, email_url};
use crate::models::{LifecycleEmail, Scope, Team, User, WebhookDelivery, WebhookDeliveryStatus, WebhookEndpoint};
use crate::notifications::{NotificationKind, queue_if_allowed};

pub const EVENTS: &[&str] = &["member.removed"];
pub const TEST_EVENT: &str = "webhook.test";
pub const MAX_ATTEMPTS: u32 = 3;
pub const MAX_CONSECUTIVE_FAILURES: i64 = 3;

pub enum DeliveryFailure {
    Response(u16),
    Error(String),
}

pub fn new_secret() -> String {
    format!("whsec_{}", laravel::str::random(64))
}

pub fn sign(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(body);
    let digest = mac.finalize().into_bytes();

    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

pub fn canonical_events(selected: &[String]) -> Vec<String> {
    EVENTS
        .iter()
        .filter(|event| selected.iter().any(|selected| selected == *event))
        .map(|event| (*event).to_owned())
        .collect()
}

pub async fn enqueue(endpoint: &WebhookEndpoint, event: &str, data: serde_json::Value) -> laravel::Result<u64> {
    let endpoint_id = endpoint.id;

    let delivery_id = db::transaction(async |_| -> laravel::Result<u64> {
        let mut delivery = create!(WebhookDelivery {
            endpoint_id: endpoint_id,
            event: event,
            payload: json!({}),
            status: WebhookDeliveryStatus::Queued,
            attempts: 0,
            response_status: None::<i64>,
            error: None::<String>,
            last_attempt_at: None::<Timestamp>,
        })
        .await?;

        let created_at = serde_json::to_value(laravel::now().timestamp())?;
        let payload = json!({
            "id": delivery.id,
            "event": event,
            "created_at": created_at,
            "data": data,
        });
        update!(delivery { payload }).await?;

        Ok(delivery.id)
    })
    .await?;

    if let Err(error) = (DeliverWebhook { delivery_id }).dispatch().await {
        let error_text = lang::get!("The delivery could not be queued.");
        let now = laravel::now().timestamp();
        db::query!(
            "UPDATE webhook_deliveries SET status = 'failed', error = {error_text}, updated_at = {now} \
             WHERE id = {delivery_id}"
        )
        .update()
        .await?;

        return Err(error);
    }

    Ok(delivery_id)
}

pub async fn record_success(delivery_id: u64, status: u16) -> laravel::Result<()> {
    let response_status = i64::from(status);
    let now = laravel::now().timestamp();

    db::transaction(async |_| -> laravel::Result<()> {
        db::query!(
            "UPDATE webhook_deliveries \
             SET status = 'succeeded', attempts = attempts + 1, response_status = {response_status}, \
                 error = NULL, last_attempt_at = {now}, updated_at = {now} \
             WHERE id = {delivery_id}"
        )
        .update()
        .await?;

        db::query!(
            "UPDATE webhook_endpoints SET failure_count = 0, updated_at = {now} \
             WHERE id = (SELECT endpoint_id FROM webhook_deliveries WHERE id = {delivery_id})"
        )
        .update()
        .await?;

        Ok(())
    })
    .await
}

#[derive(db::FromRow)]
struct FailureCount {
    failure_count: i64,
}

pub async fn record_failure(delivery_id: u64, endpoint_id: u64, outcome: &DeliveryFailure) -> laravel::Result<()> {
    let (response_status, error): (Option<i64>, Option<String>) = match outcome {
        DeliveryFailure::Response(status) => (Some(i64::from(*status)), None),
        DeliveryFailure::Error(message) => (None, Some(message.clone())),
    };
    let now = laravel::now().timestamp();

    let disabled_now = db::transaction(async |_| -> laravel::Result<bool> {
        db::query!(
            "UPDATE webhook_deliveries \
             SET status = 'failed', attempts = attempts + 1, response_status = {response_status}, \
                 error = {error}, last_attempt_at = {now}, updated_at = {now} \
             WHERE id = {delivery_id}"
        )
        .update()
        .await?;

        let updated = db::query!(
            "UPDATE webhook_endpoints SET failure_count = failure_count + 1, updated_at = {now} \
             WHERE id = {endpoint_id} RETURNING failure_count"
        )
        .update_returning_as::<FailureCount>()
        .await?;

        let reached_threshold = updated.is_some_and(|row| row.failure_count >= MAX_CONSECUTIVE_FAILURES);

        if reached_threshold {
            db::query!("UPDATE webhook_endpoints SET enabled = false, updated_at = {now} WHERE id = {endpoint_id}")
                .update()
                .await?;
        }

        Ok(reached_threshold)
    })
    .await?;

    if disabled_now
        && let Some(endpoint) = WebhookEndpoint::find(endpoint_id).await?
        && let Some(team) = Team::find(endpoint.team_id).await?
    {
        notify_disabled(&endpoint, &team).await?;
    }

    Ok(())
}

pub async fn notify_disabled(_endpoint: &WebhookEndpoint, team: &Team) -> laravel::Result<()> {
    let period = laravel::now().format("%Y-%m-%d").to_string();

    if !LifecycleEmail::claim(Scope::Team(team.id), "webhook_disabled", &period).await? {
        return Ok(());
    }

    let team_id = team.id;
    let owner_ids: Vec<u64> = db::query!(
        "SELECT users.id FROM team_user JOIN users ON users.id = team_user.user_id \
         WHERE team_user.team_id = {team_id} AND team_user.role = 'owner' ORDER BY users.id"
    )
    .select_as::<u64>()
    .await?;

    let webhooks_url = email_url(&route!(webhook_endpoints::index, team)?)?;

    for owner_id in owner_ids {
        let Some(owner) = User::find(owner_id).await? else {
            continue;
        };

        let email = WebhookDisabled {
            team_name: team.name.clone(),
            webhooks_url: webhooks_url.clone(),
        };
        let recipient = &owner;

        queue_if_allowed(&owner, NotificationKind::Always, async || {
            mail::to(recipient).queue(email).await
        })
        .await?;
    }

    Ok(())
}
