use laravel::db::{self, col};
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::{create, joined, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::team_dashboards;
use crate::models::{Team, TeamMembership, TeamRole, User};

#[laravel::input(fills = Team)]
#[validate(authenticated)]
pub struct TeamName {
    #[validate(required, max_length(255))]
    pub name: String,
}

pub const MAX_OWNED_TEAMS: i64 = 10;

pub async fn create() -> Page {
    head::merge(Head::new().title(lang::get!("Create team")));

    inertia::render("teams/Create", props! {})
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<TeamName>,
) -> laravel::Result<Redirect> {
    let team = db::transaction(async |_| {
        let _: Option<u64> = db::table("users")
            .filter(col("id").eq(user.id))
            .lock_for_update()
            .value("id")
            .await?;

        let user_id = user.id;
        let owned: i64 = db::query!("SELECT COUNT(*) FROM team_user WHERE user_id = {user_id} AND role = 'owner'")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);

        if owned >= MAX_OWNED_TEAMS {
            invalid!(
                name => lang::get!("You can own at most :max teams.", max = MAX_OWNED_TEAMS)
            );
        }

        let team = create!(Team {
            name: &form.name,
            personal: false,
        })
        .await?;

        team.users()
            .attach((&user, joined!(TeamMembership { role: TeamRole::Owner })))
            .await?;

        update!(user {
            current_team_id: Some(team.id)
        })
        .await?;

        Ok(team)
    })
    .await?;

    Ok(redirect!(team_dashboards::show, &team))
}
