use laravel::auth::Authenticate;
use laravel::prelude::*;

use crate::http::guards::ApiKeyGuard;
use crate::http::handlers::api_v1;
use crate::http::middleware::{add_log_context, api_key, localize};
use crate::models::ApiKeyScope;

pub fn group(route: &mut Router, routes: impl FnOnce(&mut Router)) {
    route
        .prefix("/api/v1")
        .middleware(Authenticate::via::<ApiKeyGuard>())
        .middleware(add_log_context)
        .middleware(localize)
        .middleware(api_key::throttle)
        .group(routes);
}

pub fn routes(route: &mut Router) {
    group(route, |route| {
        route
            .get("/team", api_v1::team::show)
            .middleware(api_key::requires(ApiKeyScope::Read));
    });
}
