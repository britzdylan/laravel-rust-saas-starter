use app::http::handlers::{dashboard, profiles};
use app::models::User;
use laravel::http::client::Attachment;
use laravel::model::update;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;

const PASSWORD: &str = "Secret123";

/// A valid 1×1 JPEG image (decodable, starts with `\xFF\xD8\xFF\xE0` and ends with `\xFF\xD9`).
const JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x01, 0x00, 0x48, 0x00, 0x48, 0x00,
    0x00, 0xff, 0xdb, 0x00, 0x43, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xc2, 0x00, 0x0b, 0x08, 0x00,
    0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00, 0xff, 0xc4, 0x00, 0x14, 0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x01, 0x3f,
    0x10, 0xff, 0xd9,
];

/// A valid 1×1 PNG image.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49,
    0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc, 0xcf, 0xc0, 0x50, 0x0f, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xa9, 0x8c,
    0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// A valid 1×1 GIF image.
const GIF: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x37, 0x61, 0x01, 0x00, 0x01, 0x00, 0x81, 0x00, 0x00, 0xff, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x08, 0x04, 0x00,
    0x01, 0x04, 0x04, 0x00, 0x3b,
];

/// A valid 1×1 BMP image.
const BMP: &[u8] = b"BM\x3a\x00\x00\x00\x00\x00\x00\x00\x36\x00\x00\x00\x28\x00\x00\x00\x01\x00\x00\x00\x01\x00\x00\x00\x01\x00\x18\x00\x00\x00\x00\x00\x04\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xff\xff\xff\x00";

/// A valid 1×1 WebP image.
const WEBP: &[u8] = b"RIFF\x1a\x00\x00\x00WEBPVP8 \x0e\x00\x00\x00\x30\x01\x00\x9d\x01\x2a\x01\x00\x01\x00\x02\x00\x34\x25\xa4\x00\x03\x70\x00\xfe\xfb\x94\x00\x00";

/// An SVG document.
const SVG: &[u8] = br#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"></svg>"#;

/// A minimal PDF document.
const PDF: &[u8] = b"%PDF-1.4\n%%EOF\n";

async fn ada() -> laravel::Result<User> {
    User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").password(PASSWORD))
        .create()
        .await
}

fn padded(bytes: &[u8], total_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(bytes);
    out.resize(total_len, 0);
    out
}

fn assert_avatar_path(path: &str, user_id: u64, expected_ext: &str) -> String {
    let prefix = format!("users/{user_id}/");
    let filename = path
        .strip_prefix(&prefix)
        .unwrap_or_else(|| panic!("expected path `{path}` to start with `{prefix}`"));
    let suffix = format!(".{expected_ext}");
    let stem = filename
        .strip_suffix(&suffix)
        .unwrap_or_else(|| panic!("expected filename `{filename}` to end with `{suffix}`"));

    assert_eq!(stem.len(), 40, "expected 40-char random stem, got `{stem}`");
    assert!(
        stem.chars().all(|c| c.is_ascii_alphanumeric()),
        "expected alphanumeric stem, got `{stem}`"
    );

    stem.to_owned()
}

#[laravel::test]
async fn users_can_upload_a_jpeg_avatar(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    let response = app
        .post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(JPEG.to_vec(), "photo.jpg"))
        .await;

    response
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let updated = User::find_or_fail(user.id).await?;
    let path = updated.avatar_path.clone().expect("avatar_path should be set");
    let stem = assert_avatar_path(&path, user.id, "jpg");
    disk.assert_exists(&path).await;
    disk.assert_contents(&path, JPEG).await;

    let served = app.get(format!("/users/{}/avatar", user.id)).acting_as(&user).await;
    served.assert_ok();
    assert_eq!(served.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(served.bytes(), JPEG);

    let expected_url = format!("/users/{}/avatar?v={stem}", user.id);
    app.get("/settings/profile")
        .acting_as(&updated)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Profile")
        .equals("auth.user.avatar_url", expected_url.as_str())
        .missing("auth.user.avatar_path");

    // US7.1: uppercase extension is accepted.
    let upper = app
        .post("/settings/profile/avatar")
        .acting_as(&updated)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(JPEG.to_vec(), "PHOTO.JPG"))
        .await;
    upper
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let after_upper = User::find_or_fail(user.id).await?;
    let upper_path = after_upper.avatar_path.expect("avatar_path should stay set");
    assert_avatar_path(&upper_path, user.id, "jpg");
    disk.assert_exists(&upper_path).await;
    disk.assert_missing(&path).await;

    Ok(())
}

#[laravel::test]
async fn an_empty_avatar_upload_is_rejected(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    let response = app
        .post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .form([] as [(&str, &str); 0])
        .await;

    response
        .assert_redirect_to("/settings/profile")
        .assert_invalid(&["avatar"])
        .assert_invalid_messages(&[("avatar", "The avatar field is required.")])
        .assert_session_missing("status");

    let unchanged = User::find_or_fail(user.id).await?;
    assert!(unchanged.avatar_path.is_none());
    let files: Vec<String> = disk.all_files("").try_collect().await?;
    assert!(files.is_empty(), "expected no files stored, got {files:?}");

    Ok(())
}

#[laravel::test]
async fn users_can_upload_a_png_avatar(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    let response = app
        .post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::fake_image("photo.png", 64, 64))
        .await;

    response
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let updated = User::find_or_fail(user.id).await?;
    let path = updated.avatar_path.clone().expect("avatar_path should be set");
    let stem = assert_avatar_path(&path, user.id, "png");
    disk.assert_exists(&path).await;

    let expected_url = format!("/users/{}/avatar?v={stem}", user.id);
    app.get("/settings/profile")
        .acting_as(&updated)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("auth.user.avatar_url", expected_url.as_str());

    // US7.1: uppercase extension is accepted.
    let upper = app
        .post("/settings/profile/avatar")
        .acting_as(&updated)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(PNG.to_vec(), "PHOTO.PNG"))
        .await;
    upper
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let after_upper = User::find_or_fail(user.id).await?;
    let upper_path = after_upper.avatar_path.expect("avatar_path should be set");
    assert_avatar_path(&upper_path, user.id, "png");
    disk.assert_exists(&upper_path).await;
    disk.assert_missing(&path).await;

    Ok(())
}

#[laravel::test]
async fn a_jpeg_with_jpeg_extension_is_accepted(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(JPEG.to_vec(), "photo.jpeg"))
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let updated = User::find_or_fail(user.id).await?;
    let path = updated.avatar_path.expect("avatar_path should be set");
    assert_avatar_path(&path, user.id, "jpg");
    disk.assert_exists(&path).await;

    Ok(())
}

#[laravel::test]
async fn replacing_an_avatar_deletes_the_old_file(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(JPEG.to_vec(), "first.jpg"))
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let after_first = User::find_or_fail(user.id).await?;
    let old_path = after_first.avatar_path.clone().expect("first avatar_path");
    let old_url = after_first.avatar_url().expect("first avatar_url");
    disk.assert_exists(&old_path).await;

    app.post("/settings/profile/avatar")
        .acting_as(&after_first)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(PNG.to_vec(), "second.png"))
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let after_second = User::find_or_fail(user.id).await?;
    let new_path = after_second.avatar_path.clone().expect("second avatar_path");
    let new_url = after_second.avatar_url().expect("second avatar_url");

    assert_ne!(old_path, new_path);
    assert_ne!(old_url, new_url);
    assert_avatar_path(&new_path, user.id, "png");
    disk.assert_missing(&old_path).await;
    disk.assert_exists(&new_path).await;

    let files: Vec<String> = disk.files(&format!("users/{}", user.id)).try_collect().await?;
    assert_eq!(files, vec![new_path]);

    Ok(())
}

#[laravel::test]
async fn a_failed_replace_keeps_the_old_avatar(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(JPEG.to_vec(), "valid.jpg"))
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let with_avatar = User::find_or_fail(user.id).await?;
    let old_path = with_avatar.avatar_path.clone().expect("avatar_path should be set");

    app.post("/settings/profile/avatar")
        .acting_as(&with_avatar)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(b"not an image".to_vec(), "bad.jpg"))
        .await
        .assert_redirect_to("/settings/profile")
        .assert_invalid(&["avatar"])
        .assert_invalid_messages(&[("avatar", "The avatar field must be a file of type: jpg, png.")])
        .assert_session_missing("status");

    let oversized = padded(PNG, 1_049_600);
    app.post("/settings/profile/avatar")
        .acting_as(&with_avatar)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(oversized, "too-big.png"))
        .await
        .assert_redirect_to("/settings/profile")
        .assert_invalid(&["avatar"])
        .assert_invalid_messages(&[("avatar", "The avatar field must not be greater than 1024 kilobytes.")])
        .assert_session_missing("status");

    let unchanged = User::find_or_fail(user.id).await?;
    assert_eq!(unchanged.avatar_path.as_deref(), Some(old_path.as_str()));
    disk.assert_exists(&old_path).await;
    let files: Vec<String> = disk.files(&format!("users/{}", user.id)).try_collect().await?;
    assert_eq!(files, vec![old_path]);

    Ok(())
}

#[laravel::test]
async fn replacing_when_the_old_file_is_missing_succeeds(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let mut user = ada().await?;
    let missing_path = format!("users/{}/missing.jpg", user.id);
    update!(user {
        avatar_path: Some(missing_path.clone())
    })
    .await?;
    disk.assert_missing(&missing_path).await;

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(PNG.to_vec(), "fresh.png"))
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let updated = User::find_or_fail(user.id).await?;
    let new_path = updated.avatar_path.expect("new avatar_path should be set");
    assert_ne!(new_path, missing_path);
    assert_avatar_path(&new_path, user.id, "png");
    disk.assert_exists(&new_path).await;

    Ok(())
}

#[laravel::test]
async fn users_can_remove_their_avatar(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(JPEG.to_vec(), "photo.jpg"))
        .await
        .assert_redirect_to_route(profiles::edit, ());

    let with_avatar = User::find_or_fail(user.id).await?;
    let old_path = with_avatar.avatar_path.clone().expect("avatar_path should be set");
    disk.assert_exists(&old_path).await;

    app.delete("/settings/profile/avatar")
        .acting_as(&with_avatar)
        .from("/settings/profile")
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been removed.");

    let after = User::find_or_fail(user.id).await?;
    assert!(after.avatar_path.is_none());
    disk.assert_missing(&old_path).await;

    app.get("/settings/profile")
        .acting_as(&after)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("auth.user.avatar_url", serde_json::Value::Null);

    app.get(format!("/users/{}/avatar", user.id))
        .acting_as(&after)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn users_without_an_avatar_have_no_avatar_url(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let user = ada().await?;

    for path in ["/settings/profile".to_owned(), dashboard_of(&user).await?] {
        app.get(&path)
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("auth.user.avatar_url", serde_json::Value::Null);
    }

    app.get(format!("/users/{}/avatar", user.id))
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn removing_when_no_avatar_exists_succeeds(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;
    let other = User::factory().create().await?;

    app.post("/settings/profile/avatar")
        .acting_as(&other)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(PNG.to_vec(), "other.png"))
        .await
        .assert_redirect_to_route(profiles::edit, ());
    let other_path = User::find_or_fail(other.id)
        .await?
        .avatar_path
        .expect("other avatar_path should be set");

    app.delete("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been removed.");

    assert!(User::find_or_fail(user.id).await?.avatar_path.is_none());
    assert_eq!(
        User::find_or_fail(other.id).await?.avatar_path.as_deref(),
        Some(other_path.as_str())
    );
    disk.assert_exists(&other_path).await;

    Ok(())
}

#[laravel::test]
async fn a_1024_kb_image_is_accepted(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    let exact_png = padded(PNG, 1_048_576);
    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(exact_png, "max.png"))
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let updated = User::find_or_fail(user.id).await?;
    let path = updated.avatar_path.expect("avatar_path should be set");
    assert_avatar_path(&path, user.id, "png");
    disk.assert_exists(&path).await;

    Ok(())
}

#[laravel::test]
async fn a_file_larger_than_1_mb_is_rejected(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    let oversized_png = padded(PNG, 1_049_600);
    let response = app
        .post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(oversized_png, "big.png"))
        .await;

    // US5.3: reaches validation (302 redirect back), not 413.
    response
        .assert_redirect_to("/settings/profile")
        .assert_invalid(&["avatar"])
        .assert_invalid_messages(&[("avatar", "The avatar field must not be greater than 1024 kilobytes.")])
        .assert_session_missing("status");

    let fake_big = app
        .post("/settings/profile/avatar")
        .acting_as(&user)
        .from("/settings/profile")
        .attach("avatar", Attachment::fake("big.png", 1025))
        .await;
    fake_big
        .assert_redirect_to("/settings/profile")
        .assert_invalid(&["avatar"])
        .assert_invalid_messages(&[("avatar", "The avatar field must not be greater than 1024 kilobytes.")])
        .assert_session_missing("status");

    assert!(User::find_or_fail(user.id).await?.avatar_path.is_none());
    let files: Vec<String> = disk.all_files("").try_collect().await?;
    assert!(files.is_empty(), "expected no files stored, got {files:?}");

    Ok(())
}

#[laravel::test]
async fn a_non_image_disguised_as_jpg_or_png_is_rejected(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    for name in ["fake.jpg", "fake.png"] {
        app.post("/settings/profile/avatar")
            .acting_as(&user)
            .from("/settings/profile")
            .attach("avatar", Attachment::from_data(b"not an image".to_vec(), name))
            .await
            .assert_redirect_to("/settings/profile")
            .assert_invalid(&["avatar"])
            .assert_invalid_messages(&[("avatar", "The avatar field must be a file of type: jpg, png.")])
            .assert_session_missing("status");
    }

    assert!(User::find_or_fail(user.id).await?.avatar_path.is_none());
    let files: Vec<String> = disk.all_files("").try_collect().await?;
    assert!(files.is_empty(), "expected no files stored, got {files:?}");

    Ok(())
}

#[laravel::test]
async fn other_image_and_svg_formats_disguised_as_png_are_rejected(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    let formats: [&[u8]; 5] = [GIF, BMP, WEBP, SVG, PDF];

    for bytes in formats {
        for name in ["pic.png", "pic.jpg"] {
            let response = app
                .post("/settings/profile/avatar")
                .acting_as(&user)
                .from("/settings/profile")
                .attach("avatar", Attachment::from_data(bytes.to_vec(), name))
                .await;

            response
                .assert_redirect_to("/settings/profile")
                .assert_invalid(&["avatar"])
                .assert_invalid_messages(&[("avatar", "The avatar field must be a file of type: jpg, png.")])
                .assert_session_missing("status");
        }
    }

    assert!(User::find_or_fail(user.id).await?.avatar_path.is_none());
    let files: Vec<String> = disk.all_files("").try_collect().await?;
    assert!(files.is_empty(), "expected no files stored, got {files:?}");

    Ok(())
}

#[laravel::test]
async fn a_wrong_extension_is_rejected(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    let cases: [(&str, &[u8]); 6] = [
        ("notes.txt", PNG),
        ("pic.gif", PNG),
        ("pic.webp", PNG),
        ("pic.svg", PNG),
        ("noext", PNG),
        ("pic.txt", JPEG),
    ];

    for (name, bytes) in cases {
        app.post("/settings/profile/avatar")
            .acting_as(&user)
            .from("/settings/profile")
            .attach("avatar", Attachment::from_data(bytes.to_vec(), name))
            .await
            .assert_redirect_to("/settings/profile")
            .assert_invalid(&["avatar"])
            .assert_invalid_messages(&[(
                "avatar",
                "The avatar field must have one of the following extensions: jpg, jpeg, png.",
            )])
            .assert_session_missing("status");
    }

    assert!(User::find_or_fail(user.id).await?.avatar_path.is_none());
    let files: Vec<String> = disk.all_files("").try_collect().await?;
    assert!(files.is_empty(), "expected no files stored, got {files:?}");

    Ok(())
}

#[laravel::test]
async fn guests_cannot_manage_avatars(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    app.post("/settings/profile/avatar")
        .attach("avatar", Attachment::from_data(PNG.to_vec(), "photo.png"))
        .await
        .assert_redirect_to("/login");

    app.delete("/settings/profile/avatar")
        .await
        .assert_redirect_to("/login");

    app.get(format!("/users/{}/avatar", user.id))
        .await
        .assert_redirect_to("/login");

    let files: Vec<String> = disk.all_files("").try_collect().await?;
    assert!(files.is_empty(), "expected no files stored, got {files:?}");

    Ok(())
}

#[laravel::test]
async fn unverified_users_cannot_manage_avatars(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let mut user = User::factory().unverified().create().await?;
    let existing = format!("users/{}/existing.png", user.id);
    disk.put(&existing, PNG).await?;
    update!(user {
        avatar_path: Some(existing.clone())
    })
    .await?;

    app.post("/settings/profile/avatar")
        .acting_as(&user)
        .attach("avatar", Attachment::from_data(PNG.to_vec(), "photo.png"))
        .await
        .assert_redirect_to("/verify-email");

    app.delete("/settings/profile/avatar")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");

    assert_eq!(
        User::find_or_fail(user.id).await?.avatar_path.as_deref(),
        Some(existing.as_str())
    );
    disk.assert_exists(&existing).await;

    // Unverified users can still view their own avatar in the header UserMenu on /verify-email.
    app.get(format!("/users/{}/avatar", user.id))
        .acting_as(&user)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn users_cannot_view_another_users_avatar(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let owner = ada().await?;
    let other = User::factory().create().await?;

    app.post("/settings/profile/avatar")
        .acting_as(&owner)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(PNG.to_vec(), "photo.png"))
        .await
        .assert_redirect_to_route(profiles::edit, ());

    let owner = User::find_or_fail(owner.id).await?;
    let path = owner.avatar_path.expect("avatar_path should be set");
    disk.assert_exists(&path).await;

    app.get(format!("/users/{}/avatar", owner.id))
        .acting_as(&other)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn deleting_the_account_deletes_the_uploaded_avatar(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = ada().await?;

    let session = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", PASSWORD)])
        .await;
    session.assert_redirect_to_route(dashboard::show, ());

    app.post("/settings/profile/avatar")
        .with_cookies_from(&session)
        .from("/settings/profile")
        .attach("avatar", Attachment::from_data(PNG.to_vec(), "photo.png"))
        .await
        .assert_redirect_to_route(profiles::edit, ())
        .assert_session_has("status", "Your avatar has been updated.");

    let with_avatar = User::find_or_fail(user.id).await?;
    let path = with_avatar.avatar_path.expect("avatar_path should be set");
    disk.assert_exists(&path).await;

    app.post("/settings/delete-account")
        .with_cookies_from(&session)
        .from("/settings/delete-account")
        .form([("current_password", PASSWORD)])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("status", "Your account has been deleted.");

    disk.assert_missing(&path).await;

    Ok(())
}

/// The dashboard of the current team of the user.
async fn dashboard_of(user: &User) -> laravel::Result<String> {
    let user = User::find_or_fail(user.id).await?;
    let team_id = user
        .current_team_id
        .ok_or_else(|| laravel::Error::msg("the user has no current team"))?;

    Ok(format!("/teams/{team_id}/dashboard"))
}
