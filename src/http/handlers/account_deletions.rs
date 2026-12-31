use laravel::auth::{Auth, Authenticated};
use laravel::hash::Password;
use laravel::head::{self, Head};
use laravel::inertia::{self, Inertia, Page, props};
use laravel::lang;
use laravel::prelude::*;

use crate::actions;
use crate::actions::account_deletion::{ClosureFailed, ClosureSteps, OnlyOwnerOfTeam};
use crate::http::handlers::account_deletions;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteAccount {
    #[validate(required, current_password)]
    pub current_password: Password,
}

pub async fn edit() -> Page {
    head::merge(Head::new().title(lang::get!("Delete account")));

    inertia::render("settings/DeleteAccount", props! {})
}

pub async fn destroy(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    steps: Inject<ClosureSteps>,
    inertia: Inertia,
    Valid(_): Valid<DeleteAccount>,
) -> laravel::Result<Redirect> {
    match actions::account_deletion::delete(user, steps).await {
        Ok(()) => {}
        Err(error) if error.is::<OnlyOwnerOfTeam>() => {
            return Ok(redirect!(account_deletions::edit).with(
                "status",
                lang::get!(
                    "You are the only owner of a team with other members. Add another owner or delete the team before you delete your account."
                ),
            ));
        }
        Err(error) if error.is::<ClosureFailed>() => {
            return Ok(redirect!(account_deletions::edit).with(
                "status",
                lang::get!("We couldn't delete your account. Please try again."),
            ));
        }
        Err(error) => return Err(error),
    }

    auth.logout_current_device().await?;
    inertia.clear_history();

    Ok(Redirect::to("/login").with("status", lang::get!("Your account has been deleted.")))
}
