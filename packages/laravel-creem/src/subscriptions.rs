//! Subscription requests against the Creem API.

use serde_json::json;

use crate::types::{
    CancelMode, Page, Subscription, SubscriptionListRequest, UpdateBehavior, UpdateSubscriptionRequest,
    build_list_query,
};
use crate::{CreemClient, CreemError};

/// Subscription operations for a configured Creem client.
#[derive(Clone, Copy)]
pub struct SubscriptionService<'a> {
    client: &'a CreemClient,
}

impl<'a> SubscriptionService<'a> {
    pub(crate) fn new(client: &'a CreemClient) -> Self {
        Self { client }
    }

    pub async fn find(&self, subscription_id: &str) -> Result<Subscription, CreemError> {
        self.client
            .get("subscriptions", &[], &[("subscription_id", subscription_id)])
            .await
    }

    pub async fn list(&self, request: SubscriptionListRequest) -> Result<Page<Subscription>, CreemError> {
        let query = build_list_query(&[], &request.extra, request.page, request.page_size);
        let query = query
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect::<Vec<_>>();

        self.client.get("subscriptions/search", &[], &query).await
    }

    pub async fn cancel(&self, subscription_id: &str, mode: CancelMode) -> Result<Subscription, CreemError> {
        let body = match mode {
            CancelMode::Scheduled => json!({"mode": "scheduled", "onExecute": "cancel"}),
            CancelMode::Immediate => json!({"mode": "immediate"}),
        };

        self.client
            .post("subscriptions/{id}/cancel", &[("id", subscription_id)], body)
            .await
    }

    pub async fn pause(&self, subscription_id: &str) -> Result<Subscription, CreemError> {
        self.client
            .post("subscriptions/{id}/pause", &[("id", subscription_id)], json!({}))
            .await
    }

    pub async fn resume(&self, subscription_id: &str) -> Result<Subscription, CreemError> {
        self.client
            .post("subscriptions/{id}/resume", &[("id", subscription_id)], json!({}))
            .await
    }

    pub async fn upgrade(
        &self,
        subscription_id: &str,
        product_id: &str,
        update_behavior: UpdateBehavior,
    ) -> Result<Subscription, CreemError> {
        let body = json!({
            "product_id": product_id,
            "update_behavior": update_behavior,
        });

        self.client
            .post("subscriptions/{id}/upgrade", &[("id", subscription_id)], body)
            .await
    }

    pub async fn update(
        &self,
        subscription_id: &str,
        request: UpdateSubscriptionRequest,
    ) -> Result<Subscription, CreemError> {
        self.client
            .post("subscriptions/{id}", &[("id", subscription_id)], request)
            .await
    }
}
