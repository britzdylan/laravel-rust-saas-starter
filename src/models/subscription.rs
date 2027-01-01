use laravel::model::model;
use laravel::prelude::Enum;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionStatus {
    Active,
    Trialing,
    Paid,
    PastDue,
    Unpaid,
    Paused,
    Expired,
    Canceled,
    ScheduledCancel,
}

impl SubscriptionStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Active | Self::Trialing | Self::Paid | Self::ScheduledCancel)
    }
}

#[model]
pub struct Subscription {
    pub id: u64,
    pub team_id: u64,
    pub creem_subscription_id: String,
    pub product_id: String,
    pub status: SubscriptionStatus,
    pub last_event_id: Option<String>,
    pub last_event_at: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Subscription {
    pub async fn active_for_team(team_id: u64) -> laravel::Result<Option<Self>> {
        let subscriptions = Self::query()
            .filter(Self::team_id.eq(team_id))
            .order_by(Self::id.desc())
            .get()
            .await?;

        Ok(subscriptions
            .into_iter()
            .find(|subscription| subscription.status.is_active()))
    }
}
