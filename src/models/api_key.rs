use laravel::db;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ApiKeyScope {
    Read,
    Write,
}

impl ApiKeyScope {
    pub const ALL: [ApiKeyScope; 2] = [Self::Read, Self::Write];

    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }

    pub fn parse_all(values: &[String]) -> Option<Vec<ApiKeyScope>> {
        if values
            .iter()
            .any(|value| !Self::ALL.iter().any(|scope| scope.name() == value))
        {
            return None;
        }

        Some(
            Self::ALL
                .iter()
                .copied()
                .filter(|scope| values.iter().any(|value| value == scope.name()))
                .collect(),
        )
    }
}

#[model]
pub struct ApiKey {
    pub id: u64,
    pub team_id: u64,
    pub created_by: u64,
    pub name: String,
    #[serde(skip)]
    pub key_hash: String,
    pub scopes: db::Json<Vec<ApiKeyScope>>,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
