use laravel::auth::Auth;
use laravel::validation::ValidRequest;

use crate::http::codes;
use crate::http::envelope::{self, Envelope};
use crate::http::handlers::sessions::Login;
use crate::models::User;

pub async fn store(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Envelope<User>> {
    let Some(user) = auth.validate(&login.email, &login.password).await? else {
        return Err(envelope::fail(401, codes::E_INVALID_CREDENTIALS));
    };

    auth.login(&user).remember(login.remember).await?;

    Ok(Envelope::ok(codes::M_AUTH_LOGIN, user))
}

pub async fn destroy(auth: Auth<User>) -> laravel::Result<Envelope<()>> {
    auth.logout().await?;

    Ok(Envelope::message(codes::M_AUTH_LOGOUT))
}
