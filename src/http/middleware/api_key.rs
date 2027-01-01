use laravel::http::{Next, Request, middleware};
use laravel::prelude::*;

use crate::http::{codes, envelope, limits};
use crate::models::{ApiKey, ApiKeyScope};

#[middleware]
pub async fn throttle(request: Request, next: Next) -> laravel::Result<Response> {
    let key_id = request.extension::<ApiKey>().or_abort(500)?.id;

    limits::api_key(key_id).handle(request, next).await
}

#[middleware]
pub async fn requires(request: Request, next: Next, scope: ApiKeyScope) -> laravel::Result<Response> {
    let key = request.extension::<ApiKey>().or_abort(500)?;

    if !key.scopes.contains(&scope) {
        return Err(envelope::fail(403, codes::E_API_KEY_SCOPE_MISSING));
    }

    Ok(next.run(request).await)
}
