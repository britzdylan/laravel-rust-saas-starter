use laravel::db::{self, col};
use laravel::inertia::{self, Props, props};
use laravel::lang;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::lang as texts;
use crate::models::{InboxNotification, Team, TeamPolicy, TeamRole, User};

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let unread_count = match &user {
            Some(user) => InboxNotification::unread_count(user.id).await?,
            None => 0,
        };
        let (current_team, teams, team_permissions, plan) = match &user {
            Some(user) => team_props(request, user).await?,
            None => (Value::Null, json!([]), no_permissions(), Value::Null),
        };
        let billing_enabled = laravel::resolve::<laravel_creem::Creem>().await?.is_configured();
        let user = user
            .map(|user| {
                let avatar_url = user.avatar_url();
                let mut value = serde_json::to_value(user)?;
                if let Some(object) = value.as_object_mut() {
                    object.insert("avatar_url".to_owned(), json!(avatar_url));
                }
                Ok::<_, serde_json::Error>(value)
            })
            .transpose()?;
        let props = props! {
            name => laravel::config().app.name.clone(),
            auth => json!({ "user": user }),
            current_team => current_team,
            teams => teams,
            team_permissions => team_permissions,
            plan => plan,
            billing_enabled => billing_enabled,
            // A partial reload must also get it, or the page keeps the message of the last response.
            status => inertia::always(request.session().ok().and_then(|session| session.get::<String>("status"))),
            unread_count => inertia::always(unread_count),
            locale => lang::locale(),
            dir => texts::direction(),
            translations => texts::page_texts(),
            codes => texts::code_texts(),
        };

        Ok(props)
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}

async fn team_props(request: &Request, user: &User) -> laravel::Result<(Value, Value, Value, Value)> {
    let current = request_team(request, user).await?;
    let plan = match &current {
        Some((team, _)) => serde_json::to_value(team.plan().await?)?,
        None => Value::Null,
    };
    let team_permissions = match &current {
        Some((team, _)) => json!({
            "view": user.can(TeamPolicy::view, team).await?,
            "manage_billing": user.can(TeamPolicy::manage_billing, team).await?,
            "manage_members": user.can(TeamPolicy::manage_members, team).await?,
            "update": user.can(TeamPolicy::update, team).await?,
            "delete": user.can(TeamPolicy::delete, team).await?,
        }),
        None => no_permissions(),
    };
    let current_team = match current {
        Some((team, role)) => json!({
            "id": team.id,
            "name": team.name,
            "personal": team.personal,
            "role": role,
        }),
        None => Value::Null,
    };
    let teams = db::table("team_user")
        .join("teams", col("teams.id").eq(col("team_user.team_id")))
        .filter(col("team_user.user_id").eq(user.id))
        .select(["teams.id", "teams.name", "team_user.role"])
        .order_by("teams.name")
        .order_by("teams.id")
        .get::<(u64, String, TeamRole)>()
        .await?;
    let teams = teams
        .into_iter()
        .map(|(id, name, role)| json!({ "id": id, "name": name, "role": role }))
        .collect::<Vec<_>>();

    Ok((current_team, json!(teams), team_permissions, plan))
}

async fn request_team(request: &Request, user: &User) -> laravel::Result<Option<(Team, TeamRole)>> {
    let Some(team_id) = request.route("team") else {
        return user.current_team().await;
    };
    let Ok(team_id) = team_id.parse::<u64>() else {
        return Ok(None);
    };
    let team = match request.bound::<Team>().await {
        Ok(team) => team,
        Err(error) if error.status() == 404 => match Team::find(team_id).await? {
            Some(team) => team,
            None => return Ok(None),
        },
        Err(error) => return Err(error),
    };

    Ok(team.role_of(user).await?.map(|role| (team, role)))
}

fn no_permissions() -> Value {
    json!({
        "view": false,
        "manage_billing": false,
        "manage_members": false,
        "update": false,
        "delete": false,
    })
}
