use laravel::lang;
use laravel::prelude::*;
use serde_json::json;

use crate::actions;
use crate::http::handlers::webhook_endpoints::{self, EndpointParams};
use crate::models::{Team, TeamPolicy, User, WebhookEndpoint};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    team: Team,
    Params(params): Params<EndpointParams>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::view, &team).await?;

    let endpoint = WebhookEndpoint::find(params.endpoint).await?.or_abort(404)?;

    if endpoint.team_id != team.id {
        return Err(laravel::abort(404));
    }

    actions::webhooks::enqueue(
        &endpoint,
        actions::webhooks::TEST_EVENT,
        json!({ "team_id": team.id, "endpoint_id": endpoint.id }),
    )
    .await?;

    Ok(redirect!(webhook_endpoints::index, &team).with("status", lang::get!("A test webhook has been queued.")))
}
