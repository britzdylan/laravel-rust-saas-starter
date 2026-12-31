use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_creem::CreemServiceProvider;

/// Every `CREEM_*` variable set to a blank value, so tests never read the developer's environment.
pub const BLANK_CREEM_ENV: [(&str, &str); 6] = [
    ("CREEM_API_KEY", ""),
    ("CREEM_WEBHOOK_SECRET", ""),
    ("CREEM_TEST_MODE", ""),
    ("CREEM_API_URL", ""),
    ("CREEM_TEST_API_URL", ""),
    ("CREEM_WEBHOOK_PATH", ""),
];

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs(BLANK_CREEM_ENV)
        .with_providers(|providers| {
            providers.add(CreemServiceProvider);
        })
}

#[allow(dead_code)]
pub fn create() -> Application {
    configure().create()
}
