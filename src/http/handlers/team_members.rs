use laravel::db::{self, col};
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::joined;
use laravel::prelude::*;
use serde_json::json;

use crate::actions;
use crate::http::handlers::team_members;
use crate::models::{Team, TeamMembership, TeamPolicy, TeamRole, User};

#[laravel::input]
#[validate(authorize(TeamPolicy::manage_members, route("team")))]
pub struct ChangeRole {
    #[validate(required, one_of([TeamRole::Owner, TeamRole::Member]))]
    pub role: TeamRole,
}

pub async fn index(Authenticated(user): Authenticated<User>, team: Team) -> laravel::Result<Page> {
    user.authorize(TeamPolicy::view, &team).await?;

    head::merge(Head::new().title(lang::get!("Members")));

    let members = db::table("team_user")
        .join("users", col("users.id").eq(col("team_user.user_id")))
        .filter(col("team_user.team_id").eq(team.id))
        .select([
            "users.id",
            "users.first_name",
            "users.last_name",
            "users.email",
            "team_user.role",
        ])
        .order_by("users.first_name")
        .order_by("users.last_name")
        .order_by("users.id")
        .get::<(u64, String, String, String, TeamRole)>()
        .await?
        .into_iter()
        .map(|(id, first_name, last_name, email, role)| {
            json!({
                "id": id,
                "first_name": first_name,
                "last_name": last_name,
                "email": email,
                "role": role,
            })
        })
        .collect::<Vec<_>>();

    Ok(inertia::render("teams/Members", props! { members => members }))
}

pub async fn update(team: Team, member: User, Valid(form): Valid<ChangeRole>) -> laravel::Result<Redirect> {
    let team_id = team.id;

    let changed = db::transaction(async |_| -> laravel::Result<bool> {
        lock_team(team_id).await?;

        let current_role = team.role_of_fresh(&member).await?.or_abort(404)?;

        if current_role == TeamRole::Owner && form.role == TeamRole::Member && owner_count(team_id).await? <= 1 {
            return Ok(false);
        }

        team.users()
            .update_join_row(&member, joined!(TeamMembership { role: form.role }))
            .await?;

        Ok(true)
    })
    .await?;

    let status = if changed {
        lang::get!("The member's role has been changed.")
    } else {
        lang::get!("The last owner cannot become a member.")
    };

    Ok(redirect!(team_members::index, &team).with("status", status))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, team: Team, member: User) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::manage_members, &team).await?;

    let team_id = team.id;

    let removed = db::transaction(async |_| -> laravel::Result<bool> {
        lock_team(team_id).await?;

        let role = team.role_of_fresh(&member).await?.or_abort(404)?;

        if role == TeamRole::Owner && owner_count(team_id).await? <= 1 {
            return Ok(false);
        }

        actions::team_members::remove(&team, &member).await?;

        Ok(true)
    })
    .await?;

    let status = if removed {
        lang::get!("The member has been removed.")
    } else {
        lang::get!("The last owner cannot be removed.")
    };

    Ok(redirect!(team_members::index, &team).with("status", status))
}

async fn lock_team(team_id: u64) -> laravel::Result<()> {
    let _: u64 = db::table("teams")
        .filter(col("id").eq(team_id))
        .lock_for_update()
        .value("id")
        .await?
        .or_abort(404)?;

    Ok(())
}

async fn owner_count(team_id: u64) -> laravel::Result<i64> {
    Ok(
        db::query!("SELECT COUNT(*) FROM team_user WHERE team_id = {team_id} AND role = 'owner'")
            .scalar::<i64>()
            .await?
            .unwrap_or(0),
    )
}
