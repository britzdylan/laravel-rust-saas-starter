use laravel::db::{self, col};
use laravel::hash;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::{joined, update};
use laravel::prelude::*;
use serde::Deserialize;

use crate::config::plans::{Limit, PlanLimit};
use crate::http::handlers::team_dashboards;
use crate::models::{Invitation, Team, TeamMembership, User};

#[derive(Deserialize)]
pub struct InvitationParams {
    pub token: String,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    invitation: Invitation,
    Params(params): Params<InvitationParams>,
) -> laravel::Result<Page> {
    check_access(&user, &invitation, &params.token).await?;
    let team = Team::find_or_fail(invitation.team_id).await?;
    let team_name = team.name;

    head::merge(Head::new().title(lang::get!("Join :team", team = &team_name)));

    let accept_url = format!("/invitations/{}/{}/accept", invitation.id, params.token);
    let decline_url = format!("/invitations/{}/{}/decline", invitation.id, params.token);

    Ok(inertia::render(
        "invitations/Show",
        props! {
            team_name => team_name,
            accept_url => accept_url,
            decline_url => decline_url,
        },
    ))
}

pub async fn accept(
    Authenticated(mut user): Authenticated<User>,
    invitation: Invitation,
    Params(params): Params<InvitationParams>,
) -> laravel::Result<Redirect> {
    let invitation_id = invitation.id;
    let show_path = format!("/invitations/{}/{}", invitation.id, params.token);

    let joined = db::transaction(async |_| -> laravel::Result<Option<Team>> {
        let invitation: Invitation = Invitation::query()
            .filter(Invitation::id.eq(invitation_id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;

        check_access(&user, &invitation, &params.token).await?;

        let team = Team::query()
            .filter(Team::id.eq(invitation.team_id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;

        let already_member = db::table("team_user")
            .filter(col("team_id").eq(team.id) & col("user_id").eq(user.id))
            .exists()
            .await?;

        if !already_member {
            if let Limit::Limited(max) = team.limit(PlanLimit::Members).await? {
                let count = db::table("team_user")
                    .filter(col("team_id").eq(team.id))
                    .count()
                    .await?;

                if count >= max {
                    return Ok(None);
                }
            }

            team.users()
                .attach((&user, joined!(TeamMembership { role: invitation.role })))
                .await?;
        }

        update!(user {
            current_team_id: Some(team.id)
        })
        .await?;

        invitation.delete().await?;

        Ok(Some(team))
    })
    .await?;

    let Some(team) = joined else {
        return Ok(Redirect::to(&show_path).with("status", lang::get!("This team has reached its member limit.")));
    };

    Ok(redirect!(team_dashboards::show, &team).with("status", lang::get!("You joined :team.", team = &team.name)))
}

pub async fn decline(
    Authenticated(user): Authenticated<User>,
    invitation: Invitation,
    Params(params): Params<InvitationParams>,
) -> laravel::Result<Redirect> {
    let invitation_id = invitation.id;

    db::transaction(async |_| -> laravel::Result<()> {
        let invitation: Invitation = Invitation::query()
            .filter(Invitation::id.eq(invitation_id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;

        check_access(&user, &invitation, &params.token).await?;

        invitation.delete().await?;

        Ok(())
    })
    .await?;

    Ok(Redirect::to("/dashboard").with("status", lang::get!("You declined the invitation.")))
}

async fn check_access(user: &User, invitation: &Invitation, token: &str) -> laravel::Result<()> {
    let token_matches = hash::check(token, &invitation.token_hash).await;
    let unexpired = laravel::now().timestamp() < invitation.expires_at;

    laravel::abort_unless(token_matches && unexpired, 404)?;
    laravel::abort_unless(invitation.email.eq_ignore_ascii_case(&user.email), 403)?;

    Ok(())
}
