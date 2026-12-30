use laravel::model::update;
use laravel::prelude::*;

use crate::http::handlers::team_dashboards;
use crate::models::{Team, User};

pub async fn store(Authenticated(mut user): Authenticated<User>, team: Team) -> laravel::Result<Redirect> {
    update!(user {
        current_team_id: Some(team.id)
    })
    .await?;

    Ok(redirect!(team_dashboards::show, &team))
}
