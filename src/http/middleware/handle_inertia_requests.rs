use laravel::inertia::{self, Props, props};
use laravel::lang;
use laravel::prelude::*;
use serde_json::json;

use crate::lang as texts;
use crate::models::{InboxNotification, User};

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let unread_count = match &user {
            Some(user) => InboxNotification::unread_count(user.id).await?,
            None => 0,
        };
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
