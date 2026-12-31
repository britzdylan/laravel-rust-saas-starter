use laravel::event::{Event, listener};
use serde_json::json;

use crate::actions;
use crate::events::teams::MemberRemoved;
use crate::models::WebhookEndpoint;

#[listener]
pub async fn deliver_member_removed(event: Event<MemberRemoved>) -> laravel::Result<()> {
    let endpoints = WebhookEndpoint::query()
        .filter(WebhookEndpoint::team_id.eq(event.team_id))
        .filter(WebhookEndpoint::enabled.eq(true))
        .order_by(WebhookEndpoint::id)
        .get()
        .await?;

    for endpoint in endpoints {
        if !endpoint.events.iter().any(|name| name == "member.removed") {
            continue;
        }

        let data = json!({
            "team_id": event.team_id,
            "user_id": event.user_id,
        });

        if let Err(error) = actions::webhooks::enqueue(&endpoint, "member.removed", data).await {
            tracing::error!(
                endpoint_id = endpoint.id,
                error = %error,
                "Webhook delivery could not be queued"
            );
        }
    }

    Ok(())
}
