use app::models::User;
use laravel::testing::prelude::*;

const OLD_PASSWORD: &str = "Secret123";

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").password(OLD_PASSWORD))
        .create()
        .await
}

#[laravel::test]
async fn users_can_update_their_profile(app: Application) -> laravel::Result<()> {
    let user = ada().await?;

    let response = app
        .patch("/api/auth/profile")
        .acting_as(&user)
        .json(json!({ "first_name": "Grace", "last_name": "Hopper" }))
        .await;

    response
        .assert_ok()
        .assert_json(json!({
            "success": true,
            "message": "M_AUTH_UPDATE_PROFILE",
            "data": {
                "id": user.id,
                "first_name": "Grace",
                "last_name": "Hopper",
                "email": user.email.as_str(),
            },
        }))
        .assert_json_missing_path("data.password")
        .assert_json_missing_path("data.remember_token");

    let updated = User::find_or_fail(user.id).await?;
    assert_eq!(updated.first_name, "Grace");
    assert_eq!(updated.last_name, "Hopper");
    assert_eq!(updated.email, user.email);

    app.get("/api/auth/me")
        .acting_as(&updated)
        .await
        .assert_ok()
        .assert_json(json!({
            "data": { "first_name": "Grace", "last_name": "Hopper", "email": user.email.as_str() }
        }));

    app.get("/settings/profile")
        .acting_as(&updated)
        .await
        .assert_inertia()
        .equals("auth.user.first_name", "Grace")
        .equals("auth.user.last_name", "Hopper");

    Ok(())
}

#[laravel::test]
async fn a_profile_update_cannot_change_other_fields(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = User::factory()
        .state(|user, _| {
            user.first_name("Ada")
                .last_name("Lovelace")
                .password(OLD_PASSWORD)
                .locale("en")
        })
        .create()
        .await?;

    let response = app
        .patch("/api/auth/profile")
        .acting_as(&user)
        .json(json!({
            "first_name": "Grace",
            "last_name": "Hopper",
            "email": "other@example.com",
            "email_verified_at": "2000-01-01T00:00:00Z",
            "id": 999999,
            "password": "Hacked999",
            "remember_token": "hacked-token",
            "created_at": "2000-01-01T00:00:00Z",
            "updated_at": "2000-01-01T00:00:00Z",
        }))
        .await;

    response.assert_ok();

    let updated = User::find_or_fail(user.id).await?;
    assert_eq!(updated.first_name, "Grace");
    assert_eq!(updated.last_name, "Hopper");
    assert_eq!(updated.email, user.email);
    assert_eq!(updated.email_verified_at, user.email_verified_at);
    assert_eq!(updated.id, user.id);
    assert_eq!(updated.remember_token, user.remember_token);
    assert_eq!(updated.created_at, user.created_at);
    assert_eq!(updated.updated_at, user.updated_at);
    assert_eq!(updated.locale.as_deref(), Some("en"));
    assert!(updated.email_verified_at.is_some());

    // The old password still signs in.
    app.post("/api/auth/login")
        .json(json!({ "email": user.email.as_str(), "password": OLD_PASSWORD }))
        .await
        .assert_ok()
        .assert_authenticated_as(&updated);

    app.post("/api/auth/login")
        .json(json!({ "email": user.email.as_str(), "password": "Hacked999" }))
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn a_profile_update_keeps_the_language_when_locale_is_omitted(app: Application) -> laravel::Result<()> {
    for locale in [Some("en"), None] {
        let user = match locale {
            Some(code) => User::factory().state(move |user, _| user.locale(code)).create().await?,
            None => User::factory().create().await?,
        };

        app.patch("/api/auth/profile")
            .acting_as(&user)
            .json(json!({ "first_name": "Grace", "last_name": "Hopper" }))
            .await
            .assert_ok();

        let updated = User::find_or_fail(user.id).await?;
        assert_eq!(updated.first_name, "Grace");
        assert_eq!(updated.last_name, "Hopper");
        assert_eq!(updated.locale.as_deref(), locale);
    }

    // The web form without a language field keeps the stored value too.
    for locale in [Some("en"), None] {
        let user = match locale {
            Some(code) => User::factory().state(move |user, _| user.locale(code)).create().await?,
            None => User::factory().create().await?,
        };

        app.post("/settings/profile")
            .acting_as(&user)
            .from("/settings/profile")
            .form([("first_name", "Grace"), ("last_name", "Hopper")])
            .await
            .assert_redirect_to("/settings/profile");

        let updated = User::find_or_fail(user.id).await?;
        assert_eq!(updated.locale.as_deref(), locale);
    }

    Ok(())
}

#[laravel::test]
async fn invalid_profile_updates_list_each_field(app: Application) -> laravel::Result<()> {
    let user = User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").locale("en"))
        .create()
        .await?;
    let long = "a".repeat(31);

    app.patch("/api/auth/profile")
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "E_VALIDATION_ERROR", "status": 422 }))
        .assert_invalid(&["first_name", "last_name"])
        .assert_valid(&["language"]);

    app.patch("/api/auth/profile")
        .acting_as(&user)
        .json(json!({ "first_name": long, "last_name": long }))
        .await
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "E_VALIDATION_ERROR", "status": 422 }))
        .assert_invalid(&["first_name", "last_name"])
        .assert_invalid_messages(&[
            (
                "first_name",
                "The first name field must not be greater than 30 characters.",
            ),
            (
                "last_name",
                "The last name field must not be greater than 30 characters.",
            ),
        ]);

    app.patch("/api/auth/profile")
        .acting_as(&user)
        .json(json!({ "first_name": "Grace", "last_name": "Hopper", "language": "de" }))
        .await
        .assert_unprocessable()
        .assert_json(json!({ "success": false, "message": "E_VALIDATION_ERROR", "status": 422 }))
        .assert_invalid(&["language"])
        .assert_valid(&["first_name", "last_name"])
        .assert_invalid_messages(&[("language", "The selected language is invalid.")]);

    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.first_name, "Ada");
    assert_eq!(unchanged.last_name, "Lovelace");
    assert_eq!(unchanged.locale.as_deref(), Some("en"));

    Ok(())
}

#[laravel::test]
async fn guests_cannot_update_a_profile(app: Application) {
    app.patch("/api/auth/profile")
        .json(json!({ "first_name": "Grace", "last_name": "Hopper" }))
        .await
        .assert_unauthorized()
        .assert_json(json!({ "success": false, "message": "E_UNAUTHENTICATED", "status": 401 }));
}

#[laravel::test]
async fn unverified_users_cannot_update_a_profile(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.patch("/api/auth/profile")
        .acting_as(&user)
        .json(json!({ "first_name": "Grace", "last_name": "Hopper" }))
        .await
        .assert_forbidden()
        .assert_json(json!({ "success": false, "message": "E_FORBIDDEN", "status": 403 }));

    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.first_name, user.first_name);
    assert_eq!(unchanged.last_name, user.last_name);

    Ok(())
}
