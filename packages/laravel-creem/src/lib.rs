//! Creem configuration, profiles and the `Creem` service for Laravel for Rust.

#![allow(clippy::result_large_err)]

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::errors::Status;
use laravel::foundation::ServiceProvider;
use laravel::http::client::{self, PendingRequest, Response};
use laravel::time::ExactDuration;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

mod checkouts;
mod customers;
mod discounts;
mod events;
mod licenses;
mod products;
mod subscriptions;
mod transactions;
mod types;
mod webhooks;

pub use checkouts::CheckoutService;
pub use customers::CustomerService;
pub use discounts::DiscountService;
pub use events::{
    CheckoutCompleted, CreemEvent, DisputeCreated, GrantAccess, PaymentFailed, RefundCreated, RevokeAccess,
    SubscriptionActive, SubscriptionCanceled, SubscriptionCreated, SubscriptionExpired, SubscriptionPaid,
    SubscriptionPastDue, SubscriptionPaused, SubscriptionScheduledCancel, SubscriptionTrialing, SubscriptionUnpaid,
    SubscriptionUpdate,
};
pub use licenses::LicenseService;
pub use products::ProductService;
pub use subscriptions::SubscriptionService;
pub use transactions::TransactionService;
pub use types::{
    CancelMode, Checkout, CheckoutCustomer, CreateCheckoutRequest, CreateFixedDiscountRequest,
    CreatePercentageDiscountRequest, CreateProductRequest, Customer, CustomerListRequest, Discount, Expandable,
    License, LicenseInstance, LicenseStatus, Mode, Page, Pagination, Product, ProductListRequest, Subscription,
    SubscriptionItem, SubscriptionListRequest, SubscriptionStatus, Transaction, TransactionListRequest, UpdateBehavior,
    UpdateCustomerRequest, UpdateSubscriptionItem, UpdateSubscriptionRequest,
};
pub use webhooks::{sign_creem_webhook, verify_creem_webhook, webhook};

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

/// The errors that configuring a Creem profile or calling the Creem API can return.
#[derive(Clone, PartialEq, Eq, thiserror::Error, Status)]
pub enum CreemError {
    #[error("Creem profile '{0}' not found in configuration.")]
    #[status(500)]
    ProfileNotFound(String),
    #[error("Creem API key is required but not configured.")]
    #[status(500)]
    MissingApiKey,
    #[error("Creem webhook secret is required but not configured for profile '{0}'.")]
    #[status(500)]
    MissingWebhookSecret(String),
    #[error("Creem API error with status {status}.")]
    #[status(502)]
    Api {
        status: u16,
        error: String,
        messages: Vec<String>,
        trace_id: Option<String>,
        body: Option<Value>,
    },
    #[error("Creem API connection failed.")]
    #[status(502)]
    Connection,
    #[error("Creem API response could not be decoded.")]
    #[status(502)]
    Decode,
    #[error("Creem request is invalid.")]
    #[status(500)]
    InvalidRequest,
}

impl fmt::Debug for CreemError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProfileNotFound(name) => formatter.debug_tuple("ProfileNotFound").field(name).finish(),
            Self::MissingApiKey => formatter.write_str("MissingApiKey"),
            Self::MissingWebhookSecret(profile) => {
                formatter.debug_tuple("MissingWebhookSecret").field(profile).finish()
            }
            Self::Api { status, .. } => formatter.debug_struct("Api").field("status", status).finish(),
            Self::Connection => formatter.write_str("Connection"),
            Self::Decode => formatter.write_str("Decode"),
            Self::InvalidRequest => formatter.write_str("InvalidRequest"),
        }
    }
}

/// A configured client for the Creem API.
#[derive(Clone)]
pub struct CreemClient {
    config: CreemConfig,
    profile: CreemProfile,
}

impl fmt::Debug for CreemClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CreemClient")
            .field(
                "base_url",
                if self.profile.test_mode {
                    &self.config.test_api_url
                } else {
                    &self.config.api_url
                },
            )
            .field("test_mode", &self.profile.test_mode)
            .finish()
    }
}

impl CreemClient {
    /// Product operations on this client.
    pub fn products(&self) -> ProductService<'_> {
        ProductService::new(self)
    }

    /// Customer operations on this client.
    pub fn customers(&self) -> CustomerService<'_> {
        CustomerService::new(self)
    }

    /// Checkout operations on this client.
    pub fn checkouts(&self) -> CheckoutService<'_> {
        CheckoutService::new(self)
    }

    /// Subscription operations on this client.
    pub fn subscriptions(&self) -> SubscriptionService<'_> {
        SubscriptionService::new(self)
    }

    /// Transaction operations on this client.
    pub fn transactions(&self) -> TransactionService<'_> {
        TransactionService::new(self)
    }

    /// Discount operations on this client.
    pub fn discounts(&self) -> DiscountService<'_> {
        DiscountService::new(self)
    }

    /// License operations on this client.
    pub fn licenses(&self) -> LicenseService<'_> {
        LicenseService::new(self)
    }

    /// Send a `GET` request and decode the JSON response.
    pub async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        url_parameters: &[(&str, &str)],
        query: &[(&str, &str)],
    ) -> Result<T, CreemError> {
        let request = self.template().get(path).url_parameters(url_parameters).query(query);

        self.send(self.with_retry(self.with_timeouts(request))).await
    }

    /// Send a `POST` request with a JSON body and decode the JSON response.
    pub async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        url_parameters: &[(&str, &str)],
        body: impl Serialize,
    ) -> Result<T, CreemError> {
        let request = self.template().post(path).url_parameters(url_parameters).json(body);

        self.send(self.with_timeouts(request)).await
    }

    /// Send a `PATCH` request with a JSON body and decode the JSON response.
    pub async fn patch<T: DeserializeOwned>(
        &self,
        path: &str,
        url_parameters: &[(&str, &str)],
        body: impl Serialize,
    ) -> Result<T, CreemError> {
        let request = self.template().patch(path).url_parameters(url_parameters).json(body);

        self.send(self.with_timeouts(request)).await
    }

    /// Send a `DELETE` request and decode the JSON response.
    pub async fn delete<T: DeserializeOwned>(
        &self,
        path: &str,
        url_parameters: &[(&str, &str)],
    ) -> Result<T, CreemError> {
        let request = self.template().delete(path).url_parameters(url_parameters);

        self.send(self.with_timeouts(request)).await
    }

    fn template(&self) -> PendingRequest {
        let base_url = if self.profile.test_mode {
            &self.config.test_api_url
        } else {
            &self.config.api_url
        };
        let api_key = self.profile.api_key.as_deref().unwrap_or_default();

        client::base_url(base_url).header("x-api-key", api_key).accept_json()
    }

    fn with_timeouts(&self, request: PendingRequest) -> PendingRequest {
        request
            .timeout(self.config.timeout)
            .total_timeout(self.config.timeout)
            .ensure_successful()
    }

    fn with_retry(&self, request: PendingRequest) -> PendingRequest {
        request
            .retry(self.config.retry_times, self.config.retry_sleep)
            .retry_when(|error, _attempt| is_retryable(error))
    }

    async fn send<T: DeserializeOwned>(&self, request: PendingRequest) -> Result<T, CreemError> {
        match request.await {
            Ok(response) => response.json::<T>().map_err(|_| CreemError::Decode),
            Err(client::Error::Status(response)) => Err(api_error(&response)),
            Err(client::Error::Decode(_)) => Err(CreemError::Decode),
            Err(_) => Err(CreemError::Connection),
        }
    }
}

fn is_retryable(error: &client::Error) -> bool {
    match error {
        client::Error::Connection(_) => true,
        client::Error::Status(response) => {
            let status = response.status().as_u16();
            status == 429 || (500..=599).contains(&status)
        }
        _ => false,
    }
}

fn api_error(response: &Response) -> CreemError {
    let status = response.status().as_u16();
    let body = serde_json::from_slice::<Value>(response.bytes()).ok();
    let object = body.as_ref().and_then(Value::as_object);

    let error = object
        .and_then(|object| object.get("error"))
        .and_then(Value::as_str)
        .unwrap_or("Error")
        .to_owned();

    let messages = match object.and_then(|object| object.get("message")) {
        Some(Value::String(message)) => vec![message.clone()],
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => vec!["Unknown error".to_owned()],
    };

    let trace_id = object
        .and_then(|object| object.get("trace_id"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    CreemError::Api {
        status,
        error,
        messages,
        trace_id,
        body,
    }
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

    /// Build an HTTP client for the active profile's Creem API.
    pub fn client(&self) -> Result<CreemClient, CreemError> {
        let profile = checked_profile(normalize_profile(&self.profile))?;

        Ok(CreemClient {
            config: self.config.clone(),
            profile,
        })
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

        let path = app.config().section::<CreemConfig>().webhook_path.trim().to_owned();
        if !path.is_empty() {
            app.routing().routes(move |route| {
                route.post(&path, webhook).middleware(verify_creem_webhook("default"));
            });
        }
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
