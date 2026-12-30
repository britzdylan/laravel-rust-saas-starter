use app::models::{Team, TeamPolicy, User};
use laravel::auth::Access;
use laravel::http::StatusCode;
use laravel::testing::prelude::*;

async fn acme_with(ada: &User, grace: &User) -> laravel::Result<Team> {
    Team::factory().named("Acme").owner(ada).member(grace).create().await
}

/// The decisions of the five abilities of the policy for the user on the team.
async fn decisions(user: &User, team: &Team) -> laravel::Result<[(&'static str, Access); 5]> {
    Ok([
        ("view", TeamPolicy::view(user, team).await?),
        ("manage_billing", TeamPolicy::manage_billing(user, team).await?),
        ("manage_members", TeamPolicy::manage_members(user, team).await?),
        ("update", TeamPolicy::update(user, team).await?),
        ("delete", TeamPolicy::delete(user, team).await?),
    ])
}

/// The status that `authorize` answers for the ability, or `None` when it allows the action.
fn status_of(decision: Access) -> Option<StatusCode> {
    decision.authorize().err().map(|error| error.status())
}

#[laravel::test]
async fn an_owner_can_do_every_team_action(_app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let grace = User::factory().create().await?;
    let acme = acme_with(&ada, &grace).await?;

    for (ability, decision) in decisions(&ada, &acme).await? {
        assert_eq!(status_of(decision), None, "{ability}");
    }

    Ok(())
}

#[laravel::test]
async fn a_member_can_view_a_team_but_not_do_the_actions_of_an_owner(_app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let grace = User::factory().create().await?;
    let acme = acme_with(&ada, &grace).await?;

    for (ability, decision) in decisions(&grace, &acme).await? {
        let expected = (ability != "view").then_some(StatusCode::FORBIDDEN);
        assert_eq!(status_of(decision), expected, "{ability}");
    }

    Ok(())
}

#[laravel::test]
async fn a_user_who_is_not_a_member_gets_a_404_for_every_ability(_app: Application) -> laravel::Result<()> {
    let ada = User::factory().create().await?;
    let grace = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let acme = acme_with(&ada, &grace).await?;

    for (ability, decision) in decisions(&outsider, &acme).await? {
        assert_eq!(status_of(decision), Some(StatusCode::NOT_FOUND), "{ability}");
    }

    Ok(())
}
