use laravel::http::{Next, Request, middleware};
use laravel::prelude::*;

use crate::http::{codes, envelope};
use crate::models::Team;

/// Refuses a team whose plan does not include the feature. Attach it after `team::member`, which
/// binds the team and refuses a non-member with 404 first.
#[middleware]
pub async fn feature(request: Request, next: Next, feature: &'static str) -> laravel::Result<Response> {
    let team: Team = request.bound().await?;

    if !team.permits(feature).await? {
        return Err(envelope::fail(403, codes::E_PLAN_REQUIRED));
    }

    Ok(next.run(request).await)
}
