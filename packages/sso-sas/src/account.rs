use serde::{Deserialize, Serialize};

use laravel::auth::Authenticatable;

/// A tenant that lets the signed-in person open this application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tenant {
    /// Never changes. Keep each tenant's data apart by this.
    pub id: String,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// The person's role in the platform: `owner`, `admin` or `member`. It says nothing about what
    /// they may do in your application.
    pub role: String,
    /// Their level in your application: `user` or `admin`.
    #[serde(default)]
    pub app_role: Option<String>,
    /// `<code>.access`, and `<code>.manage` for an `admin`.
    #[serde(default)]
    pub permissions: Vec<String>,
}

impl Tenant {
    pub fn is_admin(&self) -> bool {
        self.app_role.as_deref() == Some("admin")
    }

    pub fn can(&self, permission: &str) -> bool {
        self.permissions.iter().any(|granted| granted == permission)
    }
}

/// Which of the application's two clients at the platform someone signed in through. It is the
/// mode of their session: a new sign-in through the other one replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    /// The client tied to the catalogue, at `/auth/sso-sas/*`. It hears about the person's
    /// tenants.
    Company,
    /// The client tied to no tenant, at `/auth/sso-candidate/*`, for anyone with an account.
    Candidate,
}

impl Audience {
    /// The name the client is registered under with Laravel's social login, which is also the
    /// segment of its routes: `/auth/sso-candidate/callback`.
    pub(crate) fn provider(self) -> &'static str {
        match self {
            Self::Company => "sso-sas",
            Self::Candidate => "sso-candidate",
        }
    }
}

/// Who the platform says someone is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// Never changes, unlike the email address. Link accounts by it.
    pub sub: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub email_verified: bool,
    pub tenants: Vec<Tenant>,
}

/// What your user model does for the platform's sign-in.
///
/// Only [`sync`](Account::sync) is required. The rest have no effect until you want them.
pub trait Account: Authenticatable {
    /// The account for this identity: found by `identity.sub`, created if there is none, and
    /// brought up to date with the name and email. Called at every sign-in, and again whenever the
    /// platform says the account changed.
    ///
    /// For a sign-in through the candidates' client, `identity.tenants` is always empty. Do not
    /// read an empty list as the person having lost every tenant without knowing which client
    /// they came through ([`Sso::audience`](crate::Sso::audience)).
    fn sync(identity: &Identity) -> impl Future<Output = laravel::Result<Self>> + Send;

    /// The platform suspended the account (`true`) or restored it (`false`). Their sessions here
    /// are already closed.
    fn suspended(sub: &str, suspended: bool) -> impl Future<Output = laravel::Result<()>> + Send {
        let _ = (sub, suspended);
        async { Ok(()) }
    }

    /// The platform deleted the account: delete or anonymise what you keep about them.
    fn deleted(sub: &str) -> impl Future<Output = laravel::Result<()>> + Send {
        let _ = sub;
        async { Ok(()) }
    }
}
