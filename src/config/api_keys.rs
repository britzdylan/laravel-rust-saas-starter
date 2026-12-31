use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct ApiKeys {
    #[env("API_KEY_PREFIX", default = "sk_")]
    pub prefix: String,
}
