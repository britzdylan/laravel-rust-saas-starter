use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::actions;
use crate::http::handlers::webhook_endpoints;
use crate::models::{Team, TeamPolicy, User, WebhookEndpoint};

#[laravel::input]
#[validate(authenticated)]
pub struct WebhookEndpointInput {
    #[validate(required, url, max_length(2048))]
    pub url: String,
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default)]
    pub enabled: bool,
}

fn validate_events(events: &[String]) -> laravel::Result<Vec<String>> {
    if events.is_empty() {
        invalid!(events => lang::get!("Choose at least one event."));
    }

    if events
        .iter()
        .any(|event| !actions::webhooks::EVENTS.contains(&event.as_str()))
    {
        invalid!(events => lang::get!("The selected events is invalid."));
    }

    Ok(actions::webhooks::canonical_events(events))
}

#[derive(Deserialize)]
pub struct EndpointParams {
    pub endpoint: u64,
}

async fn load_endpoint(team: &Team, id: u64) -> laravel::Result<WebhookEndpoint> {
    let endpoint = WebhookEndpoint::find(id).await?.or_abort(404)?;

    if endpoint.team_id != team.id {
        return Err(laravel::abort(404));
    }

    Ok(endpoint)
}

pub async fn index(Authenticated(user): Authenticated<User>, team: Team) -> laravel::Result<Page> {
    user.authorize(TeamPolicy::view, &team).await?;

    head::merge(Head::new().title(lang::get!("Webhooks")));

    let endpoints = WebhookEndpoint::query()
        .filter(WebhookEndpoint::team_id.eq(team.id))
        .order_by(WebhookEndpoint::id)
        .get()
        .await?
        .into_iter()
        .map(|endpoint| {
            json!({
                "id": endpoint.id,
                "url": &endpoint.url,
                "events": &endpoint.events,
                "enabled": endpoint.enabled,
                "secret": endpoint.secret.to_string(),
            })
        })
        .collect::<Vec<Value>>();

    Ok(inertia::render(
        "teams/Webhooks",
        props! {
            endpoints => endpoints,
            available_events => actions::webhooks::EVENTS,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    team: Team,
    Valid(form): Valid<WebhookEndpointInput>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::view, &team).await?;

    let events = validate_events(&form.events)?;
    let secret = actions::webhooks::new_secret();

    create!(WebhookEndpoint {
        team_id: team.id,
        url: &form.url,
        events,
        secret: &secret,
        enabled: form.enabled,
        failure_count: 0,
    })
    .await?;

    Ok(redirect!(webhook_endpoints::index, &team).with("status", lang::get!("The webhook endpoint has been created.")))
}

pub async fn edit(
    Authenticated(user): Authenticated<User>,
    team: Team,
    Params(params): Params<EndpointParams>,
) -> laravel::Result<Page> {
    user.authorize(TeamPolicy::view, &team).await?;
    let endpoint = load_endpoint(&team, params.endpoint).await?;

    head::merge(Head::new().title(lang::get!("Edit webhook")));

    Ok(inertia::render(
        "teams/WebhookEdit",
        props! {
            endpoint => json!({
                "id": endpoint.id,
                "url": &endpoint.url,
                "events": &endpoint.events,
                "enabled": endpoint.enabled,
            }),
            available_events => actions::webhooks::EVENTS,
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    team: Team,
    Params(params): Params<EndpointParams>,
    Valid(form): Valid<WebhookEndpointInput>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::view, &team).await?;
    let endpoint = load_endpoint(&team, params.endpoint).await?;

    let events = validate_events(&form.events)?;
    let failure_count = if form.enabled { 0 } else { endpoint.failure_count };
    let mut endpoint = endpoint;

    update!(endpoint {
        url: form.url,
        events: events,
        enabled: form.enabled,
        failure_count: failure_count,
    })
    .await?;

    Ok(redirect!(webhook_endpoints::index, &team).with("status", lang::get!("The webhook endpoint has been saved.")))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    team: Team,
    Params(params): Params<EndpointParams>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::view, &team).await?;
    let endpoint = load_endpoint(&team, params.endpoint).await?;

    endpoint.delete().await?;

    Ok(redirect!(webhook_endpoints::index, &team).with("status", lang::get!("The webhook endpoint has been deleted.")))
}
