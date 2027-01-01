use laravel::db;
use laravel::model::{create, update};
use laravel_creem::CreemEvent;
use serde_json::Value;

use crate::events::billing::SubscriptionChanged;
use crate::models::{Subscription, SubscriptionStatus, Team};

pub async fn apply_subscription_event(
    event: &CreemEvent,
    status: SubscriptionStatus,
) -> laravel::Result<Option<SubscriptionChanged>> {
    let Some(creem_subscription_id) = extract_subscription_id(&event.object) else {
        log_ignored_event(event, "missing subscription id");
        return Ok(None);
    };

    db::transaction(async |_| {
        let existing = Subscription::query()
            .filter(Subscription::creem_subscription_id.eq(&creem_subscription_id))
            .lock_for_update()
            .first()
            .await?;

        if let Some(mut existing) = existing {
            let applies = match (existing.last_event_at, existing.last_event_id.as_deref()) {
                (Some(last_event_at), Some(last_event_id)) => {
                    (event.created_at, event.event_id.as_str()) > (last_event_at, last_event_id)
                }
                _ => true,
            };

            if !applies {
                return Ok(None);
            }

            let previous_status = existing.status;
            let previous_product_id = existing.product_id.clone();
            let product_id = extract_product_id(&event.object).unwrap_or_else(|| existing.product_id.clone());
            let status_changed = previous_status != status;
            let product_changed = product_id != previous_product_id;

            update!(existing {
                status: status,
                product_id: product_id.clone(),
                last_event_id: Some(event.event_id.clone()),
                last_event_at: Some(event.created_at),
            })
            .await?;

            if !status_changed && !product_changed {
                return Ok(None);
            }

            return Ok(Some(SubscriptionChanged {
                team_id: existing.team_id,
                subscription_id: existing.id,
                creem_subscription_id: existing.creem_subscription_id,
                product_id,
                status,
                previous_status: Some(previous_status),
                previous_product_id: Some(previous_product_id),
            }));
        }

        let Some(product_id) = extract_product_id(&event.object) else {
            log_ignored_event(event, "missing product id");
            return Ok(None);
        };

        let Some(team_id) = extract_team_id(&event.object) else {
            log_ignored_event(event, "missing team id");
            return Ok(None);
        };

        let Some(team) = Team::find(team_id).await? else {
            log_ignored_event(event, "unknown team");
            return Ok(None);
        };

        let created = create!(Subscription {
            team_id: team.id,
            creem_subscription_id: creem_subscription_id,
            product_id: product_id,
            status: status,
            last_event_id: Some(event.event_id.clone()),
            last_event_at: Some(event.created_at),
        })
        .await?;

        Ok(Some(SubscriptionChanged {
            team_id: created.team_id,
            subscription_id: created.id,
            creem_subscription_id: created.creem_subscription_id,
            product_id: created.product_id,
            status: created.status,
            previous_status: None,
            previous_product_id: None,
        }))
    })
    .await
}

pub fn parse_status(object: &Value) -> Option<SubscriptionStatus> {
    match object.get("status")?.as_str()?.trim() {
        "active" => Some(SubscriptionStatus::Active),
        "trialing" => Some(SubscriptionStatus::Trialing),
        "paid" => Some(SubscriptionStatus::Paid),
        "past_due" => Some(SubscriptionStatus::PastDue),
        "unpaid" => Some(SubscriptionStatus::Unpaid),
        "paused" => Some(SubscriptionStatus::Paused),
        "expired" => Some(SubscriptionStatus::Expired),
        "canceled" => Some(SubscriptionStatus::Canceled),
        "scheduled_cancel" => Some(SubscriptionStatus::ScheduledCancel),
        _ => None,
    }
}

pub(crate) fn log_ignored_event(event: &CreemEvent, reason: &str) {
    tracing::warn!(
        event_id = event.event_id.as_str(),
        event_type = event.event_type.as_str(),
        reason,
        "Creem webhook event ignored"
    );
}

fn trimmed_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn extract_subscription_id(object: &Value) -> Option<String> {
    trimmed_string(object.get("id"))
}

fn extract_product_id(object: &Value) -> Option<String> {
    match object.get("product")? {
        Value::String(_) => trimmed_string(object.get("product")),
        Value::Object(product) => trimmed_string(product.get("id")),
        _ => None,
    }
}

fn extract_team_id(object: &Value) -> Option<u64> {
    let value = object.get("metadata")?.get("team_id")?;

    match value {
        Value::String(text) => {
            let text = text.trim();
            if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            text.parse::<u64>().ok()
        }
        Value::Number(number) => number.as_u64(),
        _ => None,
    }
}
