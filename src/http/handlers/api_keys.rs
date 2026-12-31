use laravel::db::{self, col};
use laravel::inertia;
use laravel::lang;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::actions;
use crate::http::handlers::team_settings;
use crate::models::{ApiKey, ApiKeyScope, Team, TeamPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct CreateApiKey {
    #[validate(required, max_length(255))]
    pub name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
}

pub const MAX_KEYS_PER_TEAM: i64 = 10;

pub async fn store(
    Authenticated(user): Authenticated<User>,
    team: Team,
    Valid(form): Valid<CreateApiKey>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::manage_api_keys, &team).await?;

    if form.scopes.is_empty() {
        invalid!(scopes => lang::get!("Choose at least one scope."));
    }

    let Some(scopes) = ApiKeyScope::parse_all(&form.scopes) else {
        invalid!(scopes => lang::get!("Choose only the read and write scopes."));
    };

    let team_id = team.id;
    let user_id = user.id;

    let new = db::transaction(async |_| {
        let _: u64 = db::table("teams")
            .filter(col("id").eq(team_id))
            .lock_for_update()
            .value("id")
            .await?
            .or_abort(404)?;

        let count: i64 = db::query!("SELECT COUNT(*) FROM api_keys WHERE team_id = {team_id}")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);

        if count >= MAX_KEYS_PER_TEAM {
            invalid!(
                name => lang::get!("You can have at most :max API keys per team.", max = MAX_KEYS_PER_TEAM)
            );
        }

        let new = actions::api_keys::new_key().await?;

        create!(ApiKey {
            team_id: team_id,
            created_by: user_id,
            name: &form.name,
            key_hash: &new.key_hash,
            scopes: &scopes,
            last_used_at: None::<Timestamp>,
        })
        .await?;

        Ok(new)
    })
    .await?;

    inertia::flash("api_key", &new.plain_text)?;

    Ok(redirect!(team_settings::edit, &team).with("status", lang::get!("The API key has been created.")))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    team: Team,
    api_key: ApiKey,
) -> laravel::Result<Redirect> {
    if api_key.team_id != team.id {
        return Err(laravel::abort(404));
    }

    user.authorize(TeamPolicy::manage_api_keys, &team).await?;

    api_key.delete().await?;

    Ok(redirect!(team_settings::edit, &team).with("status", lang::get!("The API key has been revoked.")))
}
