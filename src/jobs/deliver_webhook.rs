use laravel::db;
use laravel::lang;
use laravel::prelude::*;
use laravel::queue::{Attempt, Queueable, job};

use crate::actions::webhooks::{self, DeliveryFailure};
use crate::models::{WebhookDelivery, WebhookDeliveryStatus, WebhookEndpoint};
use crate::safe_http;

#[derive(Queueable)]
pub struct DeliverWebhook {
    pub delivery_id: u64,
}

#[job(tries = 3)]
impl DeliverWebhook {
    async fn handle(self, attempt: &Attempt) -> laravel::Result<()> {
        let delivery_id = self.delivery_id;

        let Some(delivery) = WebhookDelivery::find(delivery_id).await? else {
            return Ok(());
        };

        if delivery.status == WebhookDeliveryStatus::Succeeded {
            return Ok(());
        }

        let Some(endpoint) = WebhookEndpoint::find(delivery.endpoint_id).await? else {
            return Ok(());
        };

        if !endpoint.enabled {
            let error = lang::get!("The webhook endpoint is disabled.");
            let now = laravel::now().timestamp();

            db::query!(
                "UPDATE webhook_deliveries \
                 SET status = 'failed', error = {error}, last_attempt_at = {now}, updated_at = {now} \
                 WHERE id = {delivery_id}"
            )
            .update()
            .await?;

            return Ok(());
        }

        let body = serde_json::to_string(&delivery.payload)?;
        let timestamp = laravel::now().timestamp().as_second();
        let timestamp_text = timestamp.to_string();
        let signature = format!(
            "sha256={}",
            webhooks::sign(&endpoint.secret, timestamp, body.as_bytes())
        );
        let id_text = delivery.id.to_string();
        let headers = [
            ("X-Webhook-Id", id_text.as_str()),
            ("X-Webhook-Event", delivery.event.as_str()),
            ("X-Webhook-Timestamp", timestamp_text.as_str()),
            ("X-Webhook-Signature", signature.as_str()),
        ];

        let failed = match safe_http::post(&endpoint.url, body.as_bytes(), &headers).await {
            Ok(response) if (200..=299).contains(&response.status.as_u16()) => {
                webhooks::record_success(delivery_id, response.status.as_u16()).await?;
                false
            }
            Ok(response) => {
                webhooks::record_failure(
                    delivery_id,
                    endpoint.id,
                    &DeliveryFailure::Response(response.status.as_u16()),
                )
                .await?;
                true
            }
            Err(error) => {
                webhooks::record_failure(delivery_id, endpoint.id, &DeliveryFailure::Error(error.to_string())).await?;
                true
            }
        };

        if failed && attempt.number() < webhooks::MAX_ATTEMPTS {
            let still_enabled = WebhookEndpoint::find(endpoint.id)
                .await?
                .is_some_and(|endpoint| endpoint.enabled);

            if still_enabled {
                match attempt.number() {
                    1 => attempt.release(10.seconds()),
                    2 => attempt.release(60.seconds()),
                    _ => {}
                }
            }
        }

        Ok(())
    }
}
