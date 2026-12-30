use laravel::prelude::*;

use crate::http::handlers::team_dashboards;
use crate::models::User;

#[laravel::auth::page(home)]
pub async fn show(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Redirect> {
    match user.current_team().await? {
        Some((team, _)) => {
            session.keep(["status"]);

            Ok(redirect!(team_dashboards::show, &team))
        }
        None => Ok(Redirect::to("/")),
    }
}
