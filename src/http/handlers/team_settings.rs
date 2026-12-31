use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use serde_json::json;

use crate::actions;
use crate::actions::team_deletion::{TeamClosureFailed, TeamClosureSteps};
use crate::http::handlers::team_settings;
use crate::http::handlers::teams::TeamName;
use crate::lang::date;
use crate::models::{ApiKey, Invitation, Team, TeamPolicy, User};

pub async fn edit(Authenticated(user): Authenticated<User>, team: Team) -> laravel::Result<Page> {
    user.authorize(TeamPolicy::update, &team).await?;

    head::merge(Head::new().title(lang::get!("Team settings")));

    let invitations = Invitation::query()
        .filter(Invitation::team_id.eq(team.id))
        .order_by(Invitation::email)
        .order_by(Invitation::id)
        .get()
        .await?
        .into_iter()
        .map(|invitation| json!({ "id": invitation.id, "email": invitation.email }))
        .collect::<Vec<_>>();

    let api_keys = ApiKey::query()
        .filter(ApiKey::team_id.eq(team.id))
        .order_by(ApiKey::id.desc())
        .get()
        .await?
        .into_iter()
        .map(|key| {
            json!({
                "id": key.id,
                "name": key.name,
                "scopes": key.scopes.iter().map(|scope| scope.name()).collect::<Vec<_>>(),
                "created_at": date(key.created_at),
                "last_used_at": key.last_used_at.map(date),
            })
        })
        .collect::<Vec<_>>();

    Ok(inertia::render(
        "teams/Settings",
        props! { invitations => invitations, api_keys => api_keys },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut team: Team,
    Valid(form): Valid<TeamName>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::update, &team).await?;

    update!(team { ..&form }).await?;

    Ok(redirect!(team_settings::edit, &team).with("status", lang::get!("Your team has been saved.")))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    team: Team,
    steps: Inject<TeamClosureSteps>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::delete, &team).await?;

    let team_id = team.id;

    match actions::team_deletion::delete(team, steps).await {
        Ok(()) => {}
        Err(error) if error.is::<TeamClosureFailed>() => {
            return Ok(redirect!(team_settings::edit, team_id)
                .with("status", lang::get!("We couldn't delete your team. Please try again.")));
        }
        Err(error) => return Err(error),
    }

    Ok(Redirect::to("/dashboard").with("status", lang::get!("The team has been deleted.")))
}
