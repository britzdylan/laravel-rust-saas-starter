use app::models::{NotificationPreferences, User};
use laravel::testing::prelude::*;

async fn preferences_of(user_id: u64) -> laravel::Result<NotificationPreferences> {
    Ok(NotificationPreferences::for_user(user_id)
        .await?
        .expect("notification preferences row"))
}

#[laravel::test]
async fn users_get_their_notification_preferences(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/api/auth/notification-preferences")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_AUTH_NOTIFICATION_PREFERENCES",
            "data": { "marketing": false, "product_updates": true, "onboarding": true },
        }))
        .assert_json_missing_path("data.user_id")
        .assert_json_missing_path("data.created_at")
        .assert_json_missing_path("data.updated_at");

    NotificationPreferences::save_for(user.id, true, false, false).await?;
    app.get("/api/auth/notification-preferences")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_AUTH_NOTIFICATION_PREFERENCES",
            "data": { "marketing": true, "product_updates": false, "onboarding": false },
        }));

    Ok(())
}

#[laravel::test]
async fn users_can_update_their_notification_preferences(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let response = app
        .patch("/api/auth/notification-preferences")
        .acting_as(&user)
        .json(json!({
            "marketing": true,
            "onboarding": false,
            "user_id": 999999,
            "created_at": "2000-01-01T00:00:00Z",
            "updated_at": "2000-01-01T00:00:00Z",
        }))
        .await;

    response
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_AUTH_UPDATE_NOTIFICATION_PREFERENCES",
            "data": { "marketing": true, "product_updates": true, "onboarding": false },
        }))
        .assert_json_missing_path("data.user_id")
        .assert_json_missing_path("data.created_at")
        .assert_json_missing_path("data.updated_at");

    let saved = preferences_of(user.id).await?;
    assert!(saved.marketing && saved.product_updates && !saved.onboarding);
    assert_eq!(saved.user_id, user.id);

    app.get("/settings/notifications")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals(
            "preferences",
            json!({ "marketing": true, "product_updates": true, "onboarding": false }),
        );

    Ok(())
}

#[laravel::test]
async fn guests_cannot_read_or_update_notification_preferences(app: Application) {
    app.get("/api/auth/notification-preferences")
        .await
        .assert_unauthorized()
        .assert_json(json!({ "success": false, "message": "E_UNAUTHENTICATED", "status": 401 }));

    app.patch("/api/auth/notification-preferences")
        .json(json!({ "marketing": true }))
        .await
        .assert_unauthorized()
        .assert_json(json!({ "success": false, "message": "E_UNAUTHENTICATED", "status": 401 }));
}

#[laravel::test]
async fn unverified_users_cannot_read_or_update_notification_preferences(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.get("/api/auth/notification-preferences")
        .acting_as(&user)
        .await
        .assert_forbidden()
        .assert_json(json!({ "success": false, "message": "E_FORBIDDEN", "status": 403 }));

    app.patch("/api/auth/notification-preferences")
        .acting_as(&user)
        .json(json!({ "marketing": true, "onboarding": false }))
        .await
        .assert_forbidden()
        .assert_json(json!({ "success": false, "message": "E_FORBIDDEN", "status": 403 }));

    let saved = preferences_of(user.id).await?;
    assert!(!saved.marketing && saved.product_updates && saved.onboarding);

    Ok(())
}

#[laravel::test]
async fn invalid_preference_values_are_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/api/auth/notification-preferences")
        .acting_as(&user)
        .json(json!({ "marketing": "maybe" }))
        .await
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "E_VALIDATION_ERROR", "status": 422 }))
        .assert_invalid(&["marketing"])
        .assert_valid(&["product_updates", "onboarding"])
        .assert_invalid_messages(&[("marketing", "The marketing field must be true or false.")]);

    let saved = preferences_of(user.id).await?;
    assert!(!saved.marketing && saved.product_updates && saved.onboarding);

    Ok(())
}
