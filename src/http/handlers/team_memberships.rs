use laravel::db;
use laravel::lang;
use laravel::prelude::*;

use crate::actions;
use crate::http::handlers::team_members;
use crate::models::{Team, TeamRole, User};

pub async fn destroy(Authenticated(user): Authenticated<User>, team: Team) -> laravel::Result<Redirect> {
    let team_id = team.id;

    let left = db::transaction(async |_| -> laravel::Result<bool> {
        let team: Team = Team::query()
            .filter(Team::id.eq(team_id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;

        let user = User::find_or_fail(user.id).await?;
        let role = team.role_of_fresh(&user).await?.or_abort(404)?;

        if role == TeamRole::Owner && owner_count(team_id).await? <= 1 {
            return Ok(false);
        }

        actions::team_members::remove(&team, &user).await?;

        Ok(true)
    })
    .await?;

    if left {
        Ok(Redirect::to("/dashboard").with("status", lang::get!("You left the team.")))
    } else {
        Ok(redirect!(team_members::index, &team).with("status", lang::get!("The last owner cannot leave the team.")))
    }
}

async fn owner_count(team_id: u64) -> laravel::Result<i64> {
    Ok(
        db::query!("SELECT COUNT(*) FROM team_user WHERE team_id = {team_id} AND role = 'owner'")
            .scalar::<i64>()
            .await?
            .unwrap_or(0),
    )
}
