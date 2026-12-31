mod common;

use std::time::Duration;

use laravel_creem::{Creem, CreemConfig, CreemProfile};

#[laravel::test]
async fn environment_values_fill_the_default_profile() {
    let app = common::configure()
        .with_envs([
            ("CREEM_API_KEY", "creem_key_123"),
            ("CREEM_WEBHOOK_SECRET", "creem_secret_456"),
            ("CREEM_TEST_MODE", "false"),
        ])
        .create();

    let creem = app.resolve::<Creem>().await;
    let config = app.config().section::<CreemConfig>();
    let profile = config.profiles.get("default").expect("the default profile");

    assert_eq!(profile.api_key, Some("creem_key_123".to_owned()));
    assert_eq!(profile.webhook_secret, Some("creem_secret_456".to_owned()));
    assert!(!profile.test_mode);
    assert!(creem.is_configured());

    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let config = app.config().section::<CreemConfig>();
    let profile = config.profiles.get("default").expect("the default profile");

    assert_eq!(profile.api_key, Some("creem_key_123".to_owned()));
    assert!(profile.test_mode);
}

#[laravel::test]
async fn urls_and_http_defaults_are_read_from_the_environment() {
    let app = common::configure()
        .with_envs([
            ("CREEM_API_URL", "https://api.example.test/v1"),
            ("CREEM_TEST_API_URL", "https://test-api.example.test/v1"),
            ("CREEM_WEBHOOK_PATH", "/hooks/creem"),
        ])
        .create();

    let config = app.config().section::<CreemConfig>();
    assert_eq!(config.api_url, "https://api.example.test/v1");
    assert_eq!(config.test_api_url, "https://test-api.example.test/v1");
    assert_eq!(config.webhook_path, "/hooks/creem");
    assert_eq!(config.timeout, Duration::from_secs(30));
    assert_eq!(config.retry_times, 3);
    assert_eq!(config.retry_sleep, Duration::from_millis(100));

    let app = common::configure()
        .with_envs([
            ("CREEM_API_URL", ""),
            ("CREEM_TEST_API_URL", ""),
            ("CREEM_WEBHOOK_PATH", ""),
        ])
        .create();

    let config = app.config().section::<CreemConfig>();
    assert_eq!(config.api_url, "https://api.creem.io/v1");
    assert_eq!(config.test_api_url, "https://test-api.creem.io/v1");
    assert_eq!(config.webhook_path, "/creem/webhook");
    assert_eq!(config.timeout, Duration::from_secs(30));
    assert_eq!(config.retry_times, 3);
    assert_eq!(config.retry_sleep, Duration::from_millis(100));
}

#[laravel::test]
async fn an_empty_key_is_the_same_as_no_key() {
    let app = common::configure().with_envs([("CREEM_API_KEY", "")]).create();

    let creem = app.resolve::<Creem>().await;
    let config = app.config().section::<CreemConfig>();
    let profile = config.profiles.get("default").expect("the default profile");

    assert_eq!(profile.api_key, None);
    assert!(!creem.is_configured());
}

#[laravel::test]
async fn a_spaces_only_key_is_the_same_as_no_key() {
    let app = common::configure().with_envs([("CREEM_API_KEY", "   ")]).create();

    let creem = app.resolve::<Creem>().await;
    let config = app.config().section::<CreemConfig>();
    let profile = config.profiles.get("default").expect("the default profile");

    assert_eq!(profile.api_key, None);
    assert!(!creem.is_configured());

    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "  key_trimmed  ")])
        .create();

    let creem = app.resolve::<Creem>().await;
    let config = app.config().section::<CreemConfig>();
    let profile = config.profiles.get("default").expect("the default profile");

    assert_eq!(profile.api_key, Some("key_trimmed".to_owned()));
    assert!(creem.is_configured());
}

#[laravel::test]
async fn a_profile_added_in_with_config_is_selected() {
    let app = common::configure()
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
