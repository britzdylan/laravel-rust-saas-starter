use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::db;
use laravel::prelude::*;

use crate::models::Team;

#[derive(Clone)]
pub struct TeamClosureContext {
    pub team_id: u64,
}

impl From<&Team> for TeamClosureContext {
    fn from(team: &Team) -> Self {
        Self { team_id: team.id }
    }
}

pub type TeamClosureStep =
    Arc<dyn Fn(TeamClosureContext) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>> + Send + Sync>;

pub struct TeamClosureSteps(pub Vec<(&'static str, TeamClosureStep)>);

#[allow(clippy::derivable_impls)]
impl Default for TeamClosureSteps {
    fn default() -> Self {
        // #25 inserts the billing step here, before any later step.
        Self(Vec::new())
    }
}

#[derive(Debug, thiserror::Error)]
#[error("closure step failed")]
pub struct TeamClosureFailed(pub &'static str, pub laravel::Error);

pub async fn delete(team: Team, steps: Inject<TeamClosureSteps>) -> laravel::Result<()> {
    let context = TeamClosureContext::from(&team);

    db::transaction(async |_| {
        for (name, step) in &steps.0 {
            step(context.clone())
                .await
                .map_err(|error| TeamClosureFailed(name, error))?;
        }

        team.delete().await?;

        Ok(())
    })
    .await
}
