use laravel::model::update;
use laravel::prelude::*;

use crate::http::codes;
use crate::http::envelope::Envelope;
use crate::http::handlers::profiles::UpdateProfile;
use crate::models::User;

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdateProfile>,
) -> laravel::Result<Envelope<User>> {
    update!(user { ..form }).await?;

    Ok(Envelope::ok(codes::M_AUTH_UPDATE_PROFILE, user))
}
