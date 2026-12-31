use laravel_creem::{Creem, CreemConfig, CreemProfile};

#[laravel::test]
async fn the_root_app_starts_without_creem_settings() {
    let app = app::testing::configure()
        .with_envs([
            ("CREEM_API_KEY", ""),
            ("CREEM_WEBHOOK_SECRET", ""),
            ("CREEM_TEST_MODE", ""),
        ])
        .create();

    let creem = app.resolve::<Creem>().await;
    assert!(!creem.is_configured());

    let config = app.config().section::<CreemConfig>();
    let default = config.profiles.get("default").expect("the default profile");

    assert_eq!(default.api_key, None);
    assert_eq!(default.webhook_secret, None);
    assert!(default.test_mode);
}

#[laravel::test]
async fn a_profile_added_in_with_config_is_selected() {
    let app = app::testing::configure()
        .with_envs([
            ("CREEM_API_KEY", ""),
            ("CREEM_WEBHOOK_SECRET", ""),
            ("CREEM_TEST_MODE", ""),
        ])
        .with_config(|config, _| {
            config.section_mut::<CreemConfig>().profiles.insert(
                "product_a".to_owned(),
                CreemProfile {
                    api_key: Some("product_a_key".to_owned()),
                    test_mode: false,
                    webhook_secret: Some("product_a_secret".to_owned()),
                },
            );
        })
        .create();

    let creem = app.resolve::<Creem>().await;
    let config = app.config().section::<CreemConfig>();

    assert_eq!(config.profiles.len(), 2);
    assert!(config.profiles.contains_key("default"));
    assert!(config.profiles.contains_key("product_a"));

    let selected = creem.profile("product_a").expect("product_a is selectable");
    assert!(selected.is_configured());
    assert!(!creem.is_configured());

    let default = config.profiles.get("default").expect("the default profile");
    assert_eq!(default.api_key, None);
    assert_eq!(default.webhook_secret, None);
    assert!(default.test_mode);
}
