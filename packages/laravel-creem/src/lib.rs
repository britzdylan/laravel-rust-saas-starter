//! Creem configuration, profiles and the `Creem` service for Laravel for Rust.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::time::ExactDuration;

const DEFAULT_API_URL: &str = "https://api.creem.io/v1";
const DEFAULT_TEST_API_URL: &str = "https://test-api.creem.io/v1";
const DEFAULT_WEBHOOK_PATH: &str = "/creem/webhook";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_RETRY_TIMES: u32 = 3;
const DEFAULT_RETRY_SLEEP: Duration = Duration::from_millis(100);

/// One Creem account's credentials and mode.
#[derive(Clone, PartialEq, Eq)]
pub struct CreemProfile {
    pub api_key: Option<String>,
    pub test_mode: bool,
    pub webhook_secret: Option<String>,
}

impl fmt::Debug for CreemProfile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CreemProfile")
            .field("api_key", &redacted(&self.api_key))
            .field("test_mode", &self.test_mode)
            .field("webhook_secret", &redacted(&self.webhook_secret))
            .finish()
    }
}

/// The Creem settings and named profiles for the application.
#[derive(Clone)]
pub struct CreemConfig {
    pub profiles: BTreeMap<String, CreemProfile>,
    pub api_url: String,
    pub test_api_url: String,
    pub webhook_path: String,
    pub timeout: ExactDuration,
    pub retry_times: u32,
    pub retry_sleep: ExactDuration,
}

impl fmt::Debug for CreemConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CreemConfig")
            .field("profiles", &self.profiles)
            .field("api_url", &self.api_url)
            .field("test_api_url", &self.test_api_url)
            .field("webhook_path", &self.webhook_path)
            .field("timeout", &self.timeout)
            .field("retry_times", &self.retry_times)
            .field("retry_sleep", &self.retry_sleep)
            .finish()
    }
}

/// The errors that configuring a Creem profile can return.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CreemError {
    #[error("Creem profile '{0}' not found in configuration.")]
    ProfileNotFound(String),
    #[error("Creem API key is required but not configured.")]
    MissingApiKey,
}

/// The Creem service with one active profile.
#[derive(Clone)]
pub struct Creem {
    config: CreemConfig,
    profile: CreemProfile,
}

impl fmt::Debug for Creem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Creem")
            .field("profile", &self.profile)
            .field("config", &self.config)
            .finish()
    }
}

impl Creem {
    fn from_config(config: CreemConfig) -> Self {
        let profile = config
            .profiles
            .get("default")
            .map(normalize_profile)
            .unwrap_or_else(empty_profile);

        Self { config, profile }
    }

    /// Select a named profile from the configuration.
    pub fn profile(&self, name: &str) -> Result<Creem, CreemError> {
        let Some(profile) = self.config.profiles.get(name) else {
            return Err(CreemError::ProfileNotFound(name.to_owned()));
        };

        Ok(Creem {
            config: self.config.clone(),
            profile: checked_profile(normalize_profile(profile))?,
        })
    }

    /// Use an inline profile without changing the configuration.
    pub fn with_config(&self, profile: CreemProfile) -> Result<Creem, CreemError> {
        Ok(Creem {
            config: self.config.clone(),
            profile: checked_profile(normalize_profile(&profile))?,
        })
    }

    /// Whether the active profile has a non-empty API key.
    pub fn is_configured(&self) -> bool {
        self.profile
            .api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty())
    }
}

/// Registers Creem's configuration and the `Creem` singleton.
pub struct CreemServiceProvider;

impl ServiceProvider for CreemServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let default = CreemProfile {
            api_key: env_string(env, "CREEM_API_KEY"),
            test_mode: env.get::<bool>("CREEM_TEST_MODE").unwrap_or(true),
            webhook_secret: env_string(env, "CREEM_WEBHOOK_SECRET"),
        };

        config.set(CreemConfig {
            profiles: BTreeMap::from([("default".to_owned(), default)]),
            api_url: env_string(env, "CREEM_API_URL").unwrap_or_else(|| DEFAULT_API_URL.to_owned()),
            test_api_url: env_string(env, "CREEM_TEST_API_URL").unwrap_or_else(|| DEFAULT_TEST_API_URL.to_owned()),
            webhook_path: env_string(env, "CREEM_WEBHOOK_PATH").unwrap_or_else(|| DEFAULT_WEBHOOK_PATH.to_owned()),
            timeout: ExactDuration::from(DEFAULT_TIMEOUT),
            retry_times: DEFAULT_RETRY_TIMES,
            retry_sleep: ExactDuration::from(DEFAULT_RETRY_SLEEP),
        });
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(async |app| {
            let config = app.config().section::<CreemConfig>().clone();

            Ok(Creem::from_config(config))
        });
    }
}

fn empty_profile() -> CreemProfile {
    CreemProfile {
        api_key: None,
        test_mode: true,
        webhook_secret: None,
    }
}

fn normalize_profile(profile: &CreemProfile) -> CreemProfile {
    CreemProfile {
        api_key: profile.api_key.clone().and_then(clean),
        test_mode: profile.test_mode,
        webhook_secret: profile.webhook_secret.clone().and_then(clean),
    }
}

fn checked_profile(profile: CreemProfile) -> Result<CreemProfile, CreemError> {
    let Some(api_key) = profile.api_key else {
        return Err(CreemError::MissingApiKey);
    };

    Ok(CreemProfile {
        api_key: Some(api_key),
        ..profile
    })
}

fn env_string(env: &Env, key: &str) -> Option<String> {
    env.get::<String>(key).and_then(clean)
}

fn clean(value: String) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn redacted(value: &Option<String>) -> Option<&'static str> {
    value.as_ref().map(|_| "[redacted]")
}
