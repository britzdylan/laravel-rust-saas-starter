use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum WebhookDeliveryStatus {
    Queued,
    Succeeded,
    Failed,
}

#[model]
pub struct WebhookEndpoint {
    pub id: u64,
    pub team_id: u64,
    pub url: String,
    pub events: Json<Vec<String>>,
    #[serde(skip)]
    pub secret: Encrypted<String>,
    pub enabled: bool,
    pub failure_count: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct WebhookDelivery {
    pub id: u64,
    pub endpoint_id: u64,
    pub event: String,
    pub payload: serde_json::Value,
    pub status: WebhookDeliveryStatus,
    pub attempts: i64,
    pub response_status: Option<i64>,
    pub error: Option<String>,
    pub last_attempt_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
