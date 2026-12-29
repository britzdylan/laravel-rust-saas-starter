use laravel::db::Condition;
use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "notifications")]
pub struct InboxNotification {
    pub id: u64,
    pub user_id: u64,
    #[column("type")]
    pub kind: String,
    pub data: serde_json::Value,
    pub read_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl InboxNotification {
    fn unread(user_id: u64) -> Condition {
        Self::user_id.eq(user_id)
            & Self::read_at.is_null()
            & Self::kind.is_in(["welcome", "password_changed", "team_invitation"])
    }

    pub async fn unread_count(user_id: u64) -> laravel::Result<u64> {
        let rows = Self::query().filter(Self::unread(user_id)).get().await?;

        Ok(rows
            .iter()
            .filter(|row| crate::notifications::inbox::message(row).is_some())
            .count() as u64)
    }

    pub async fn unread_newest(user_id: u64, limit: u64) -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(Self::unread(user_id))
            .order_by(Self::created_at.desc())
            .order_by(Self::id.desc())
            .limit(limit)
            .get()
            .await
    }
}
