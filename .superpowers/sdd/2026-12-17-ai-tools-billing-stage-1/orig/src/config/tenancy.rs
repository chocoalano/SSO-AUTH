use std::fmt;

use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Tenancy {
    /// A user allowed to create databases and roles. Only the provisioning worker needs it.
    #[env("TENANCY_ADMIN_URL")]
    pub admin_url: Option<String>,
    #[env("DATABASE_URL")]
    pub database_url: Option<String>,
    /// Starts the name of every tenant database and role on the server.
    #[env("TENANCY_PREFIX", default = "esas")]
    pub prefix: String,
    /// The one password every tenant's runtime roles sign in with. Applications need it too.
    #[env("TENANCY_SHARED_PASSWORD", required)]
    pub shared_password: String,
    #[env("TENANCY_BACKUP_PATH")]
    pub backup_path: Option<String>,
}

/// The connection URLs and the shared password never reach a log through a dump of the settings.
impl fmt::Debug for Tenancy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Tenancy")
            .field("prefix", &self.prefix)
            .finish_non_exhaustive()
    }
}
