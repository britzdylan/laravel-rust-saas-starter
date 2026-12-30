use laravel::model::model;
use laravel::time::Timestamp;

use crate::models::TeamRole;

#[model]
pub struct Invitation {
    pub id: u64,
    pub team_id: u64,
    pub email: String,
    pub role: TeamRole,
    #[serde(skip)]
    pub token_hash: String,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
