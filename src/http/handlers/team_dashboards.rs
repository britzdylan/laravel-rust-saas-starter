use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::prelude::*;

use crate::models::{Team, TeamPolicy, User};

pub async fn show(Authenticated(user): Authenticated<User>, team: Team) -> laravel::Result<Page> {
    user.authorize(TeamPolicy::view, &team).await?;

    head::merge(Head::new().title(lang::get!("Dashboard")));

    Ok(inertia::render("Dashboard", props! {}))
}
