use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::prelude::*;

use crate::http::handlers::{
    account_deletions, api_keys, appearance, avatars, dashboard, email_changes, email_verifications,
    invitation_responses, invitations, notification_preferences, password_reset_links, password_resets, passwords,
    profiles, registrations, sessions, team_dashboards, team_members, team_memberships, team_settings, team_switches,
    teams, webhook_endpoints, webhook_tests, welcome,
};
use crate::http::limits;
use crate::http::middleware::team;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/register", registrations::create);
        route
            .post("/register", registrations::store)
            .middleware(limits::registrations());

        route.get("/login", sessions::create);
        route.post("/login", sessions::store).middleware(limits::sign_ins());

        route.get("/forgot-password", password_reset_links::create);
        route
            .post("/forgot-password", password_reset_links::store)
            .middleware(limits::password_reset_links());

        route
            .get("/reset-password/{token}", password_resets::create)
            .middleware(limits::password_reset_checks());
        route
            .post("/reset-password", password_resets::store)
            .middleware(limits::password_resets());
    });

    // `signed_in` counts by user, so it must run after `Authenticate`.
    route
        .middleware(Authenticate)
        .middleware(limits::signed_in())
        .group(|route| {
            route.post("/logout", sessions::destroy);

            route.get("/verify-email", email_verifications::create);
            route
                .post("/verify-email", email_verifications::store)
                .middleware(limits::verification_resends());
            route
                .get("/verify-email/{id}/{hash}", email_verifications::show)
                .middleware(limits::verifications());

            route.get("/users/{user}/avatar", avatars::show);

            route.middleware(RequireVerifiedEmail).group(|route| {
                route.get("/dashboard", dashboard::show);
                route.get("/teams/create", teams::create);
                route.post("/teams", teams::store);
                route.middleware(team::member).group(|route| {
                    route.get("/teams/{team}/dashboard", team_dashboards::show);
                    route.get("/teams/{team}/members", team_members::index);
                    route.patch("/teams/{team}/members/{user}", team_members::update);
                    route.delete("/teams/{team}/members/{user}", team_members::destroy);
                    route.delete("/teams/{team}/membership", team_memberships::destroy);
                    route.get("/teams/{team}/settings", team_settings::edit);
                    route.post("/teams/{team}/settings", team_settings::update);
                    route.delete("/teams/{team}/settings", team_settings::destroy);
                    route.post("/teams/{team}/api-keys", api_keys::store);
                    route.delete("/teams/{team}/api-keys/{api_key}", api_keys::destroy);
                    route.post("/teams/{team}/switch", team_switches::store);
                    route
                        .post("/teams/{team}/invitations", invitations::store)
                        .middleware(limits::invitations());
                    route
                        .post("/teams/{team}/invitations/{invitation}/resend", invitations::resend)
                        .middleware(limits::invitation_resends());
                    route.delete("/teams/{team}/invitations/{invitation}", invitations::destroy);
                    route.get("/teams/{team}/webhooks", webhook_endpoints::index);
                    route.post("/teams/{team}/webhooks", webhook_endpoints::store);
                    route.get("/teams/{team}/webhooks/{endpoint}/edit", webhook_endpoints::edit);
                    route.post("/teams/{team}/webhooks/{endpoint}", webhook_endpoints::update);
                    route.delete("/teams/{team}/webhooks/{endpoint}", webhook_endpoints::destroy);
                    route.post("/teams/{team}/webhooks/{endpoint}/test", webhook_tests::store);
                });
                route.get("/invitations/{invitation}/{token}", invitation_responses::show);
                route.post("/invitations/{invitation}/{token}/accept", invitation_responses::accept);
                route.post(
                    "/invitations/{invitation}/{token}/decline",
                    invitation_responses::decline,
                );
                route.redirect("/settings", "/settings/appearance");
                route.get("/settings/appearance", appearance::show);
                route.get("/settings/profile", profiles::edit);
                route.post("/settings/profile", profiles::update);
                route
                    .post("/settings/profile/avatar", avatars::store)
                    .middleware(limits::avatar_updates());
                route
                    .delete("/settings/profile/avatar", avatars::destroy)
                    .middleware(limits::avatar_updates());
                route.get("/settings/email", email_changes::edit);
                route
                    .post("/settings/email", email_changes::store)
                    .middleware(limits::email_changes());
                route
                    .post("/settings/email/resend", email_changes::resend)
                    .middleware(limits::email_change_resends());
                route.delete("/settings/email", email_changes::destroy);
                route
                    .get("/settings/email/confirm/{id}/{token}", email_changes::confirm)
                    .middleware(limits::email_change_confirms());
                route.get("/settings/password", passwords::edit);
                route
                    .post("/settings/password", passwords::update)
                    .middleware(limits::password_changes());
                route.get("/settings/notifications", notification_preferences::edit);
                route
                    .post("/settings/notifications", notification_preferences::update)
                    .middleware(limits::notification_preferences());
                route.get("/settings/delete-account", account_deletions::edit);
                route
                    .post("/settings/delete-account", account_deletions::destroy)
                    .middleware(limits::account_deletions());
            });
        });

    route.fallback(async || laravel::abort(404));
}
