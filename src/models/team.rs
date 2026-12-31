use laravel::auth::{Access, policy};
use laravel::db::{self, col};
use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, join_row, joined, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::config::plans::{Limit, Plan, PlanLimit, Plans};
use crate::models::{Subscription, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TeamRole {
    Owner,
    Member,
}

#[model]
pub struct Team {
    pub id: u64,
    pub name: String,
    pub personal: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub users: BelongsToMany<User, TeamMembership>,
}

#[join_row(table = "team_user")]
pub struct TeamMembership {
    pub role: TeamRole,
}

impl TeamMembership {
    pub fn owner() -> Self {
        Self { role: TeamRole::Owner }
    }

    pub fn member() -> Self {
        Self { role: TeamRole::Member }
    }
}

impl Team {
    pub async fn role_of(&self, user: &User) -> laravel::Result<Option<TeamRole>> {
        laravel::once_for((self.id, user.id), |(team_id, user_id)| async move {
            Self::query_role(team_id, user_id).await
        })
        .await
    }

    /// Reads the role from the database, without the per-request cache.
    pub(crate) async fn role_of_fresh(&self, user: &User) -> laravel::Result<Option<TeamRole>> {
        Self::query_role(self.id, user.id).await
    }

    async fn query_role(team_id: u64, user_id: u64) -> laravel::Result<Option<TeamRole>> {
        db::table("team_user")
            .filter(col("team_id").eq(team_id) & col("user_id").eq(user_id))
            .value("role")
            .await
    }

    pub async fn plan(&self) -> laravel::Result<Plan> {
        let Some(subscription) = Subscription::active_for_team(self.id).await? else {
            return Ok(Plans::default_plan());
        };

        match Plans::plan_for_product_id(&subscription.product_id) {
            Some(plan) => Ok(plan),
            None => {
                tracing::warn!(
                    product_id = subscription.product_id.as_str(),
                    team_id = self.id,
                    "Unknown Creem product id; using the default plan"
                );
                Ok(Plans::default_plan())
            }
        }
    }

    pub async fn permits(&self, feature: &str) -> laravel::Result<bool> {
        Ok(self.plan().await?.permits(feature))
    }

    pub async fn limit(&self, limit: PlanLimit) -> laravel::Result<Limit> {
        Ok(self.plan().await?.limit(limit))
    }
}

pub struct TeamPolicy;

#[policy]
impl TeamPolicy {
    pub async fn view(user: &User, team: &Team) -> laravel::Result<Access> {
        Ok(Self::decide(team.role_of(user).await?, false))
    }

    pub async fn manage_billing(user: &User, team: &Team) -> laravel::Result<Access> {
        Ok(Self::decide(team.role_of(user).await?, true))
    }

    pub async fn manage_members(user: &User, team: &Team) -> laravel::Result<Access> {
        Ok(Self::decide(team.role_of(user).await?, true))
    }

    pub async fn manage_api_keys(user: &User, team: &Team) -> laravel::Result<Access> {
        Ok(Self::decide(team.role_of(user).await?, true))
    }

    pub async fn update(user: &User, team: &Team) -> laravel::Result<Access> {
        Ok(Self::decide(team.role_of(user).await?, true))
    }

    pub async fn delete(user: &User, team: &Team) -> laravel::Result<Access> {
        let role = team.role_of(user).await?;

        if team.personal && role.is_some() {
            return Ok(Access::deny_with_status(403));
        }

        Ok(Self::decide(role, true))
    }
}

impl TeamPolicy {
    fn decide(role: Option<TeamRole>, owners_only: bool) -> Access {
        match role {
            Some(TeamRole::Owner) => Access::allow(),
            Some(TeamRole::Member) if !owners_only => Access::allow(),
            Some(TeamRole::Member) => Access::deny_with_status(403),
            None => Access::deny_as_not_found(),
        }
    }
}

#[factory(Team)]
pub struct TeamFactory;

impl TeamFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Team> {
        create!(Team {
            name: fake.company(),
            personal: false,
        })
    }

    pub fn personal(self) -> Self {
        self.state(|team, fake| team.personal(true).name(fake.name()))
    }

    pub fn named(self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.state(move |team, _| team.name(&name))
    }

    pub fn owner(self, user: &User) -> Self {
        self.with_membership(user, TeamRole::Owner)
    }

    pub fn member(self, user: &User) -> Self {
        self.with_membership(user, TeamRole::Member)
    }

    fn with_membership(self, user: &User, role: TeamRole) -> Self {
        let user = user.clone();

        self.after_creating(move |team| {
            let user = user.clone();

            async move {
                team.users().attach((&user, joined!(TeamMembership { role }))).await?;
                Ok(())
            }
        })
    }
}
