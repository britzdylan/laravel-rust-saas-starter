use laravel::config::Section;
use laravel::time::ExactDuration;

#[derive(Debug, Clone, Section)]
pub struct SafeHttp {
    #[env("SAFE_HTTP_ALLOW_PRIVATE", default = false)]
    pub allow_private: bool,
    #[env("SAFE_HTTP_TIMEOUT", seconds, default = 10)]
    pub timeout: ExactDuration,
    #[env("SAFE_HTTP_MAX_RESPONSE_BYTES", default = 1_048_576)]
    pub max_response_bytes: u64,
}

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct Creem {
    #[env("CREEM_API_KEY")]
    pub api_key: Option<String>,
    #[env("CREEM_WEBHOOK_SECRET")]
    pub webhook_secret: Option<String>,
    #[env("CREEM_TEST_MODE", default = true)]
    pub test_mode: bool,
}

impl Creem {
    pub fn is_configured(&self) -> bool {
        self.api_key
            .as_deref()
            .map(str::trim)
            .is_some_and(|key| !key.is_empty())
    }
}

/// Proxies allowed to set `X-Forwarded-*` headers, such as the reverse proxy in front of the app.
#[derive(Debug, Clone, Section)]
pub struct Proxies {
    #[env("TRUSTED_PROXIES", separator = ",")]
    pub trusted: Vec<String>,
}
