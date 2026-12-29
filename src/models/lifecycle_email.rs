use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    User(u64),
    Team(u64),
}

impl Scope {
    pub fn scope_type(&self) -> &'static str {
        match self {
            Self::User(_) => "user",
            Self::Team(_) => "team",
        }
    }

    pub fn id(&self) -> u64 {
        match self {
            Self::User(id) | Self::Team(id) => *id,
        }
    }
}

#[model]
pub struct LifecycleEmail {
    pub id: u64,
    pub scope_type: String,
    pub scope_id: u64,
    pub kind: String,
    pub period: String,
    pub claimed_at: Timestamp,
}

impl LifecycleEmail {
    pub async fn claim(scope: Scope, kind: &str, period: &str) -> laravel::Result<bool> {
        let scope_type = scope.scope_type();
        let scope_id = i64::try_from(scope.id())
            .map_err(|_| laravel::Error::msg("lifecycle email scope_id exceeds bigint range"))?;

        let result = db::query!(
            "INSERT INTO lifecycle_emails (scope_type, scope_id, kind, period, claimed_at) \
             VALUES ({scope_type}, {scope_id}, {kind}, {period}, NOW()) \
             ON CONFLICT (scope_type, scope_id, kind, period) DO NOTHING"
        )
        .insert()
        .await?;

        Ok(result.rows_affected() == 1)
    }
}
