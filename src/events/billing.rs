use laravel::event::Event;

use crate::models::SubscriptionStatus;

#[derive(Event, Clone, Debug)]
pub struct SubscriptionChanged {
    pub team_id: u64,
    pub subscription_id: u64,
    pub creem_subscription_id: String,
    pub product_id: String,
    pub status: SubscriptionStatus,
    pub previous_status: Option<SubscriptionStatus>,
    pub previous_product_id: Option<String>,
}
