use laravel::http::{Next, Request, middleware};
use laravel::prelude::*;

use crate::http::{codes, envelope};
use crate::models::Team;

/// Refuses a request when the bound team's plan does not include `feature`.
///
/// Attach it after `team::member`, so a non-member gets 404 before the plan is checked.
#[middleware]
pub async fn feature(request: Request, next: Next, feature: &'static str) -> laravel::Result<Response> {
    let team: Team = request.bound().await?;

    if !team.permits(feature).await? {
        return Err(envelope::fail(403, codes::E_PLAN_REQUIRED));
    }

    Ok(next.run(request).await)
}
