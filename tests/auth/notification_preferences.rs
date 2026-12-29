use app::http::handlers::notification_preferences;
use app::models::{NotificationPreferences, User};
use laravel::testing::prelude::*;

fn acme() -> Application {
    app::testing::configure().with_env("APP_NAME", "Acme").create()
}

async fn preferences_of(user_id: u64) -> laravel::Result<NotificationPreferences> {
    Ok(NotificationPreferences::for_user(user_id)
        .await?
        .expect("notification preferences row"))
}

#[laravel::test(app = acme)]
async fn a_signed_in_user_sees_the_notification_preferences_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_head()
        .title("Notifications · Acme");
    app.get("/settings/notifications")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("settings/Notifications")
        .equals(
            "preferences",
            json!({ "marketing": false, "product_updates": true, "onboarding": true }),
        );

    Ok(())
}

#[laravel::test]
async fn users_can_change_their_notification_preferences(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let success = "Your notification preferences have been saved.";

    app.post("/settings/notifications")
        .acting_as(&user)
        .from("/settings/notifications")
        .form([("marketing", "1"), ("product_updates", "1"), ("onboarding", "1")])
        .await
        .assert_redirect_to_route(notification_preferences::edit, ())
        .assert_session_has("status", success);

    let saved = preferences_of(user.id).await?;
    assert!(saved.marketing && saved.product_updates && saved.onboarding);
    app.get("/settings/notifications")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("settings/Notifications")
        .equals(
            "preferences",
            json!({ "marketing": true, "product_updates": true, "onboarding": true }),
        );

    // An unchecked checkbox is omitted from the form and becomes `false`.
    app.post("/settings/notifications")
        .acting_as(&user)
        .from("/settings/notifications")
        .form([("marketing", "1")])
        .await
        .assert_redirect_to_route(notification_preferences::edit, ())
        .assert_session_has("status", success);

    let saved = preferences_of(user.id).await?;
    assert!(saved.marketing && !saved.product_updates && !saved.onboarding);
    app.get("/settings/notifications")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("settings/Notifications")
        .equals(
            "preferences",
            json!({ "marketing": true, "product_updates": false, "onboarding": false }),
        );

    // Saving all three off, then back to the defaults, shows the status both times.
    app.post("/settings/notifications")
        .acting_as(&user)
        .from("/settings/notifications")
        .form([] as [(&str, &str); 0])
        .await
        .assert_redirect_to_route(notification_preferences::edit, ())
        .assert_session_has("status", success);
    let saved = preferences_of(user.id).await?;
    assert!(!saved.marketing && !saved.product_updates && !saved.onboarding);

    app.post("/settings/notifications")
        .acting_as(&user)
        .from("/settings/notifications")
        .form([("product_updates", "1"), ("onboarding", "1")])
        .await
        .assert_redirect_to_route(notification_preferences::edit, ())
        .assert_session_has("status", success);
    let saved = preferences_of(user.id).await?;
    assert!(!saved.marketing && saved.product_updates && saved.onboarding);
    app.get("/settings/notifications")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("settings/Notifications")
        .equals(
            "preferences",
            json!({ "marketing": false, "product_updates": true, "onboarding": true }),
        );

    Ok(())
}

#[laravel::test]
async fn invalid_preferences_are_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/settings/notifications")
        .acting_as(&user)
        .from("/settings/notifications")
        .form([("marketing", "maybe"), ("product_updates", "1"), ("onboarding", "1")])
        .await
        .assert_redirect_to("/settings/notifications")
        .assert_invalid(&["marketing"])
        .assert_valid(&["product_updates", "onboarding"])
        .assert_invalid_messages(&[("marketing", "The marketing field must be true or false.")])
        .assert_session_missing("status");

    let saved = preferences_of(user.id).await?;
    assert!(!saved.marketing && saved.product_updates && saved.onboarding);

    Ok(())
}
