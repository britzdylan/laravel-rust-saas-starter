use std::sync::Arc;

use laravel::cookie::EncryptCookies;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::{ConvertEmptyStringsToNull, PreventRequestForgery};
use laravel::session::StartSession;
use laravel::validation::PasswordRule;
use laravel::{Application, inertia, model};

use crate::actions::account_deletion::ClosureSteps;
use crate::actions::team_deletion::TeamClosureSteps;
use crate::config::services::{Creem, Proxies};
use crate::http::envelope;
use crate::http::middleware::{HandleInertiaRequests, add_log_context, localize};
use crate::models::User;
use crate::services::billing::BillingProvider;
use crate::services::creem::CreemBilling;
use crate::{routes, smtp};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    smtp::register(Application::configure())
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|app| {
            app.instance(PasswordRule::min(8).max(255).letters().mixed_case().numbers());
            app.instance(ClosureSteps::default());
            app.instance(TeamClosureSteps::default());
            app.singleton_as(async |app| {
                let settings = app.config().section::<Creem>().clone();
                Ok(Arc::new(CreemBilling::from_config(&settings)) as Arc<dyn BillingProvider>)
            });
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .routes(routes::health::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            let proxies = &config.section::<Proxies>().trusted;

            if !proxies.is_empty() {
                middleware.trust_proxies(proxies);
            }

            middleware.replace(ConvertEmptyStringsToNull::except(["name"]));

            middleware.web(|web| {
                web.append(add_log_context)
                    .append(localize)
                    .append(inertia::middleware(HandleInertiaRequests));
            });

            // The API shares the web session cookie, since apps are served from one domain...
            middleware.api(|api| {
                api.append(EncryptCookies::default())
                    .append(StartSession)
                    .append(PreventRequestForgery::default())
                    .append(add_log_context)
                    .append(localize);
            });
        })
        // The app is open to the internet, so a client must not choose the IDs of its traces.
        .with_logging(|logging, _| {
            logging.continue_incoming_traces(false);
        })
        .with_errors(|errors, _| {
            errors.respond(envelope::render_error);
        })
}

pub fn create() -> Application {
    configure().create()
}
