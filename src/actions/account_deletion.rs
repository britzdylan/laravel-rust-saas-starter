use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::db::{self, col};
use laravel::mail::{self, Address};
use laravel::prelude::*;

use crate::actions;
use crate::actions::team_deletion::TeamClosureSteps;
use crate::mail::AccountDeleted;
use crate::models::{Team, TeamRole, User};
use crate::notifications::{NotificationKind, queue_if_allowed};

#[derive(Clone)]
pub struct ClosureContext {
    pub user_id: u64,
    pub email: String,
    pub first_name: String,
    pub locale: Option<String>,
}

impl From<&User> for ClosureContext {
    fn from(user: &User) -> Self {
        Self {
            user_id: user.id,
            email: user.email.clone(),
            first_name: user.first_name.clone(),
            locale: user.locale.clone(),
        }
    }
}

pub type ClosureStep =
    Arc<dyn Fn(ClosureContext) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>> + Send + Sync>;

pub struct ClosureSteps(pub Vec<(&'static str, ClosureStep)>);

impl Default for ClosureSteps {
    fn default() -> Self {
        Self(vec![
            (
                "delete teams",
                Arc::new(|context| {
                    Box::pin(async move {
                        delete_teams(context.user_id).await?;
                        Ok(())
                    })
                }),
            ),
            (
                "delete tokens",
                Arc::new(|context| {
                    Box::pin(async move {
                        let user_id = context.user_id;
                        db::query!("DELETE FROM personal_access_tokens WHERE user_id = {user_id}")
                            .delete()
                            .await?;
                        Ok(())
                    })
                }),
            ),
            (
                "delete sessions",
                Arc::new(|context| {
                    Box::pin(async move {
                        let user_id = context.user_id;
                        db::query!("DELETE FROM sessions WHERE user_id = {user_id}")
                            .delete()
                            .await?;
                        Ok(())
                    })
                }),
            ),
            (
                "delete stored files",
                Arc::new(|context| {
                    Box::pin(async move {
                        laravel::storage::delete_directory(&format!("users/{}", context.user_id)).await?;
                        Ok(())
                    })
                }),
            ),
        ])
    }
}

#[derive(Debug, thiserror::Error)]
#[error("closure step failed")]
pub struct ClosureFailed(pub &'static str, pub laravel::Error);

#[derive(Debug, thiserror::Error)]
#[error("the user is the only owner of a team with other members")]
pub struct OnlyOwnerOfTeam(pub u64);

struct UserTeam {
    team: Team,
    role: TeamRole,
    members: i64,
    owners: i64,
}

async fn delete_teams(user_id: u64) -> laravel::Result<()> {
    let team_ids = db::table("team_user")
        .join("teams", col("teams.id").eq(col("team_user.team_id")))
        .filter(col("team_user.user_id").eq(user_id))
        .select(["teams.id"])
        .order_by("teams.id")
        .get::<u64>()
        .await?;

    let mut teams = Vec::new();

    for team_id in team_ids {
        let Some(team) = Team::query()
            .filter(Team::id.eq(team_id))
            .lock_for_update()
            .first()
            .await?
        else {
            continue;
        };

        let role: Option<TeamRole> = db::table("team_user")
            .filter(col("team_id").eq(team_id) & col("user_id").eq(user_id))
            .value("role")
            .await?;

        let Some(role) = role else {
            continue;
        };

        let members = db::query!("SELECT COUNT(*) FROM team_user WHERE team_id = {team_id}")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let owners = db::query!("SELECT COUNT(*) FROM team_user WHERE team_id = {team_id} AND role = 'owner'")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);

        teams.push(UserTeam {
            team,
            role,
            members,
            owners,
        });
    }

    for entry in &teams {
        if !entry.team.personal && entry.role == TeamRole::Owner && entry.members > 1 && entry.owners == 1 {
            return Err(OnlyOwnerOfTeam(entry.team.id).into());
        }
    }

    let (to_delete, to_leave): (Vec<UserTeam>, Vec<UserTeam>) = teams
        .into_iter()
        .partition(|entry| entry.team.personal || entry.members == 1);

    let team_steps: Inject<TeamClosureSteps> = laravel::resolve::<TeamClosureSteps>().await?;

    for entry in to_delete {
        actions::team_deletion::delete(entry.team, team_steps.clone()).await?;
    }

    let user = User::find_or_fail(user_id).await?;

    for entry in to_leave {
        actions::team_members::remove(&entry.team, &user).await?;
    }

    Ok(())
}

pub async fn delete(user: User, steps: Inject<ClosureSteps>) -> laravel::Result<()> {
    let context = ClosureContext::from(&user);

    db::transaction(async |_| {
        for (name, step) in &steps.0 {
            match step(context.clone()).await {
                Ok(()) => {}
                Err(error) if error.is::<OnlyOwnerOfTeam>() => return Err(error),
                Err(error) => return Err(ClosureFailed(name, error).into()),
            }
        }

        let address = Address::from(&user);
        let deleted = AccountDeleted {
            first_name: user.first_name.clone(),
        };

        queue_if_allowed(&user, NotificationKind::Always, async || {
            mail::to(address).queue(deleted).await
        })
        .await?;
        user.delete().await?;

        Ok(())
    })
    .await
}
