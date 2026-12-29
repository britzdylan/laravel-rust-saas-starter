use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::db;
use laravel::mail::{self, Address};
use laravel::prelude::*;

use crate::mail::AccountDeleted;
use crate::models::User;
use crate::notifications::{NotificationKind, queue_if_allowed};

#[derive(Clone)]
pub struct ClosureContext {
    pub user_id: u64,
    pub email: String,
    pub first_name: String,
    pub locale: Option<String>,
}

impl From<&User> for ClosureContext {
    fn from(user: &User) -> Self {
        Self {
            user_id: user.id,
            email: user.email.clone(),
            first_name: user.first_name.clone(),
            locale: user.locale.clone(),
        }
    }
}

pub type ClosureStep =
    Arc<dyn Fn(ClosureContext) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>> + Send + Sync>;

pub struct ClosureSteps(pub Vec<(&'static str, ClosureStep)>);

impl Default for ClosureSteps {
    fn default() -> Self {
        Self(vec![
            (
                "delete tokens",
                Arc::new(|context| {
                    Box::pin(async move {
                        let user_id = context.user_id;
                        db::query!("DELETE FROM personal_access_tokens WHERE user_id = {user_id}")
                            .delete()
                            .await?;
                        Ok(())
                    })
                }),
            ),
            (
                "delete sessions",
                Arc::new(|context| {
                    Box::pin(async move {
                        let user_id = context.user_id;
                        db::query!("DELETE FROM sessions WHERE user_id = {user_id}")
                            .delete()
                            .await?;
                        Ok(())
                    })
                }),
            ),
            (
                "delete stored files",
                Arc::new(|context| {
                    Box::pin(async move {
                        laravel::storage::delete_directory(&format!("users/{}", context.user_id)).await?;
                        Ok(())
                    })
                }),
            ),
        ])
    }
}

#[derive(Debug, thiserror::Error)]
#[error("closure step failed")]
pub struct ClosureFailed(pub &'static str, pub laravel::Error);

pub async fn delete(user: User, steps: Inject<ClosureSteps>) -> laravel::Result<()> {
    let context = ClosureContext::from(&user);

    db::transaction(async |_| {
        for (name, step) in &steps.0 {
            step(context.clone())
                .await
                .map_err(|error| ClosureFailed(name, error))?;
        }

        let address = Address::from(&user);
        let deleted = AccountDeleted {
            first_name: user.first_name.clone(),
        };

        queue_if_allowed(&user, NotificationKind::Always, async || {
            mail::to(address).queue(deleted).await
        })
        .await?;
        user.delete().await?;

        Ok(())
    })
    .await
}
