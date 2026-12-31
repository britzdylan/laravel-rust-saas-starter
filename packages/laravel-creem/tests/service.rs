mod common;

use laravel_creem::{Creem, CreemConfig, CreemError, CreemProfile};

#[laravel::test]
async fn profile_selects_the_named_profile() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "default_key")])
        .with_config(|config, _| {
            config.section_mut::<CreemConfig>().profiles.insert(
                "product_a".to_owned(),
                CreemProfile {
                    api_key: Some("product_a_key".to_owned()),
                    test_mode: true,
                    webhook_secret: None,
                },
            );
        })
        .create();

    let creem = app.resolve::<Creem>().await;
    assert!(creem.is_configured());

    let default = creem.profile("default").expect("the default profile");
    assert!(default.is_configured());
    assert!(creem.is_configured());

    let product_a = creem.profile("product_a").expect("the product_a profile");
    assert!(product_a.is_configured());
    assert!(creem.is_configured());
}

#[laravel::test]
async fn with_config_accepts_a_valid_profile() {
    let app = common::create();
    let creem = app.resolve::<Creem>().await;

    let inline = creem
        .with_config(CreemProfile {
            api_key: Some("inline_key".to_owned()),
            test_mode: false,
            webhook_secret: None,
        })
        .expect("a valid inline profile");

    assert!(inline.is_configured());
}

#[laravel::test]
async fn unknown_profile_returns_profile_not_found() {
    let app = common::create();
    let creem = app.resolve::<Creem>().await;

    let error = creem.profile("missing").expect_err("the profile is not configured");

    assert_eq!(error, CreemError::ProfileNotFound("missing".to_owned()));
    assert_eq!(error.to_string(), "Creem profile 'missing' not found in configuration.");
}

#[laravel::test]
async fn a_named_profile_without_a_key_returns_missing_api_key() {
    for api_key in [None, Some(String::new()), Some("   ".to_owned())] {
        let app = common::configure()
            .with_envs([("CREEM_API_KEY", "default_key")])
            .with_config(move |config, _| {
                config.section_mut::<CreemConfig>().profiles.insert(
                    "product_a".to_owned(),
                    CreemProfile {
                        api_key,
                        test_mode: true,
                        webhook_secret: None,
                    },
                );
            })
            .create();

        let creem = app.resolve::<Creem>().await;
        let error = creem.profile("product_a").expect_err("product_a has no key");

        assert_eq!(error, CreemError::MissingApiKey);
        assert_eq!(error.to_string(), "Creem API key is required but not configured.");
        assert!(creem.is_configured());
        assert!(creem.profile("default").is_ok());
    }

    let app = common::configure().with_envs([("CREEM_API_KEY", "   ")]).create();
    let creem = app.resolve::<Creem>().await;
    let error = creem.profile("default").expect_err("the default key is blank");

    assert_eq!(error, CreemError::MissingApiKey);
    assert_eq!(error.to_string(), "Creem API key is required but not configured.");
}

#[laravel::test]
async fn with_config_with_an_empty_key_returns_missing_api_key_and_keeps_the_default() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "default_key")])
        .create();
    let creem = app.resolve::<Creem>().await;

    for api_key in [None, Some(String::new()), Some("   ".to_owned())] {
        let error = creem
            .with_config(CreemProfile {
                api_key,
                test_mode: true,
                webhook_secret: None,
            })
            .expect_err("the inline key is empty");

        assert_eq!(error, CreemError::MissingApiKey);
        assert_eq!(error.to_string(), "Creem API key is required but not configured.");

        let config = app.config().section::<CreemConfig>();
        let default = config.profiles.get("default").expect("the default profile");
        assert_eq!(default.api_key, Some("default_key".to_owned()));
        assert!(creem.is_configured());
    }
}

#[laravel::test]
async fn debug_output_redacts_keys_and_secrets() {
    let sentinels = [
        "key_sentinel_xyz",
        "secret_sentinel_xyz",
        "key_product_sentinel",
        "secret_product_sentinel",
    ];

    let app = common::configure()
        .with_config(|config, _| {
            let section = config.section_mut::<CreemConfig>();

            section.profiles.insert(
                "default".to_owned(),
                CreemProfile {
                    api_key: Some("key_sentinel_xyz".to_owned()),
                    test_mode: true,
                    webhook_secret: Some("secret_sentinel_xyz".to_owned()),
                },
            );

            section.profiles.insert(
                "product_a".to_owned(),
                CreemProfile {
                    api_key: Some("key_product_sentinel".to_owned()),
                    test_mode: false,
                    webhook_secret: Some("secret_product_sentinel".to_owned()),
                },
            );
        })
        .create();

    let creem = app.resolve::<Creem>().await;
    let config = app.config().section::<CreemConfig>();
    let default = config.profiles.get("default").expect("the default profile");
    let product_a = config.profiles.get("product_a").expect("the product_a profile");
    let named = creem.profile("product_a").expect("product_a is selectable");
    let inline = creem
        .with_config(CreemProfile {
            api_key: Some("key_sentinel_xyz".to_owned()),
            test_mode: false,
            webhook_secret: Some("secret_sentinel_xyz".to_owned()),
        })
        .expect("a valid inline profile");

    let debug_outputs = [
        ("CreemProfile", format!("{:?}", default)),
        ("CreemProfile", format!("{:?}", product_a)),
        ("CreemConfig", format!("{:?}", config)),
        ("Creem", format!("{:?}", *creem)),
        ("Creem", format!("{:?}", named)),
        ("Creem", format!("{:?}", inline)),
    ];

    for (type_name, debug) in debug_outputs {
        assert!(debug.starts_with(type_name), "{debug} does not start with {type_name}");

        for sentinel in sentinels {
            assert!(!debug.contains(sentinel), "{debug} leaks {sentinel}");
        }
    }

    let empty = CreemProfile {
        api_key: None,
        test_mode: true,
        webhook_secret: None,
    };
    let debug = format!("{:?}", empty);

    assert!(debug.starts_with("CreemProfile"));
    assert!(debug.contains("None"));
    for sentinel in sentinels {
        assert!(!debug.contains(sentinel), "{debug} leaks {sentinel}");
    }
}
