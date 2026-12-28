use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct AppAccess {
    /// How many times a day applications may let someone into one tenant.
    #[env("APP_ACCESS_DAILY_LIMIT", default = 500)]
    pub daily_limit: u64,
}
