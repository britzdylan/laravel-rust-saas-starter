use laravel::http::{Next, Request, middleware};
use laravel::prelude::*;

use crate::models::{Team, User};

#[middleware]
pub async fn member(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let team: Team = request.bound().await?;
    team.role_of(&user).await?.or_abort(404)?;

    Ok(next.run(request).await)
}
