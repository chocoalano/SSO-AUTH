use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

/// Sign in with Apple needs a signing key in place of a client secret.
#[derive(Debug, Clone, Section)]
pub struct Apple {
    #[env("APPLE_CLIENT_ID")]
    pub client_id: Option<String>,
    #[env("APPLE_TEAM_ID")]
    pub team_id: Option<String>,
    #[env("APPLE_KEY_ID")]
    pub key_id: Option<String>,
    #[env("APPLE_PRIVATE_KEY_PATH")]
    pub private_key_path: Option<String>,
}
