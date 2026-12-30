use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, join_row, joined, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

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
