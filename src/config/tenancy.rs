use std::fmt;

use laravel::config::Section;

use crate::models::SupportMode;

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
    /// Signs in as the login that reads a tenant's database without its sensitive columns. Only the
    /// `support` queue's worker needs it; the provisioner reads its password to set it.
    #[env("TENANCY_SUPPORT_RO_URL")]
    pub support_ro_url: Option<String>,
    /// The same for the login that reads sensitive columns too.
    #[env("TENANCY_SUPPORT_PII_URL")]
    pub support_pii_url: Option<String>,
    /// The login that will write, in a later phase. Left empty, it cannot sign in.
    #[env("TENANCY_SUPPORT_RW_URL")]
    pub support_rw_url: Option<String>,
}

impl Tenancy {
    /// The address a session of this mode signs in with, if this process was given one.
    pub fn support_url(&self, mode: SupportMode) -> Option<&str> {
        self.login_url(mode.name())
    }

    /// The same by the name of the support role: `ro`, `pii` or `rw`.
    pub fn login_url(&self, mode: &str) -> Option<&str> {
        let url = match mode {
            "ro" => &self.support_ro_url,
            "pii" => &self.support_pii_url,
            "rw" => &self.support_rw_url,
            _ => return None,
        };

        url.as_deref().filter(|url| !url.trim().is_empty())
    }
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
