use laravel::model::update;

use crate::events::teams::MemberRemoved;
use crate::models::{Team, User};

pub async fn remove(team: &Team, member: &User) -> laravel::Result<()> {
    team.users().detach(member).await?;

    if member.current_team_id == Some(team.id) {
        let personal_team_id = member
            .teams()
            .query()
            .filter(Team::personal.eq(true))
            .order_by(Team::id)
            .first()
            .await?
            .map(|team| team.id);

        update!(User::query().filter(User::id.eq(member.id)) {
            current_team_id: personal_team_id,
        })
        .await?;
    }

    MemberRemoved {
        team_id: team.id,
        user_id: member.id,
    }
    .dispatch()
    .await?;

    Ok(())
}
