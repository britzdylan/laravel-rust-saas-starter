use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::db::col;
use laravel::model::update;
use laravel::prelude::*;

use crate::actions::api_keys;
use crate::models::{ApiKey, Team, User};

#[singleton]
pub struct ApiKeyGuard;

impl RequestGuard for ApiKeyGuard {
    type User = User;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>> {
        let Some(plain) = request.bearer_token() else {
            return Err(challenge());
        };

        let hash = api_keys::hash_key(plain);
        let Some(mut key) = ApiKey::query().filter(ApiKey::key_hash.eq(&hash)).first().await? else {
            return Err(challenge());
        };

        let Some(team) = Team::find(key.team_id).await? else {
            return Err(challenge());
        };

        let Some(user) = User::find(key.created_by).await? else {
            return Err(challenge());
        };

        let clock = laravel::now();
        let now = clock.timestamp();
        let cutoff = clock.minus(1.minutes()).timestamp();
        let updated = update!(ApiKey::query()
            .filter(ApiKey::id.eq(key.id))
            .filter(col("last_used_at").is_null() | col("last_used_at").le(cutoff)) {
            last_used_at: Some(now),
        })
        .await?;

        if updated == 1 {
            key.last_used_at = Some(now);
        }

        request.extensions_mut().insert(key);
        request.extensions_mut().insert(team);

        Ok(Some(user))
    }
}

fn challenge() -> laravel::Error {
    laravel::abort(401).with_header("WWW-Authenticate", "Bearer")
}
