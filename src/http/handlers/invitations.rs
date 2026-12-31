use laravel::db::{self, col};
use laravel::lang;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::config::plans::{Limit, PlanLimit};
use crate::http::handlers::team_settings;
use crate::http::limits;
use crate::models::{Invitation, Team, TeamPolicy, TeamRole, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Invite {
    #[transform(lowercase)]
    #[validate(required, email, max_length(254))]
    pub email: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    team: Team,
    Valid(form): Valid<Invite>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::manage_members, &team).await?;

    let email = form.email;
    let is_member = db::table("team_user")
        .join("users", col("users.id").eq(col("team_user.user_id")))
        .filter(col("team_user.team_id").eq(team.id) & col("users.email").eq(&email))
        .exists()
        .await?;

    if is_member {
        invalid!(email => lang::get!("This person is already a member of this team."));
    }

    let already_invited = db::table("invitations")
        .filter(col("team_id").eq(team.id) & col("email").eq(&email))
        .exists()
        .await?;

    if already_invited {
        invalid!(email => lang::get!("An invitation has already been sent to this email address."));
    }

    if let Limit::Limited(max) = team.limit(PlanLimit::Members).await? {
        let members = db::table("team_user")
            .filter(col("team_id").eq(team.id))
            .count()
            .await?;

        if members >= max {
            invalid!(email => lang::get!("This team has reached its member limit."));
        }
    }

    limits::email_to(&email).await?;

    let issued = actions::invitations::new_invitation().await?;
    let team_id = team.id;
    let team_name = team.name.clone();

    let result = db::transaction(async |_| -> laravel::Result<()> {
        let invitation = create!(Invitation {
            team_id: team_id,
            email: &email,
            role: TeamRole::Member,
            token_hash: &issued.token_hash,
            expires_at: issued.expires_at,
        })
        .await?;

        actions::invitations::send_email(invitation.id, &team_name, &email, &issued.token).await?;

        Ok(())
    })
    .await;

    match result {
        Ok(()) => {}
        Err(error) if db::is_unique_violation(&error) => {
            invalid!(email => lang::get!("An invitation has already been sent to this email address."));
        }
        Err(error) => return Err(error),
    }

    Ok(redirect!(team_settings::edit, &team).with("status", lang::get!("The invitation has been sent.")))
}

pub async fn resend(
    Authenticated(user): Authenticated<User>,
    team: Team,
    invitation: Invitation,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::manage_members, &team).await?;

    if invitation.team_id != team.id {
        return Err(laravel::abort(404));
    }

    limits::email_to(&invitation.email).await?;

    let invitation_id = invitation.id;
    let team_id = team.id;
    let email = invitation.email;
    let team_name = team.name.clone();

    db::transaction(async |_| -> laravel::Result<()> {
        let mut invitation: Invitation = Invitation::query()
            .filter(Invitation::id.eq(invitation_id))
            .filter(Invitation::team_id.eq(team_id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;

        let issued = actions::invitations::new_invitation().await?;
        update!(invitation {
            token_hash: issued.token_hash,
            expires_at: issued.expires_at,
        })
        .await?;

        actions::invitations::send_email(invitation_id, &team_name, &email, &issued.token).await?;

        Ok(())
    })
    .await?;

    Ok(redirect!(team_settings::edit, &team).with("status", lang::get!("The invitation has been sent again.")))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    team: Team,
    invitation: Invitation,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::manage_members, &team).await?;

    if invitation.team_id != team.id {
        return Err(laravel::abort(404));
    }

    invitation.delete().await?;

    Ok(redirect!(team_settings::edit, &team).with("status", lang::get!("The invitation has been cancelled.")))
}
