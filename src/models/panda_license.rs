use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp};
use serde::{Deserialize, Serialize};

/// A subscription to the Panda Panel package, for one production domain.
#[model]
pub struct PandaLicense {
    pub id: u64,
    /// Kept readable, because buyers lose theirs.
    #[serde(skip)]
    pub key: Encrypted<String>,
    #[serde(skip)]
    pub key_hash: String,
    /// The key's last characters, to tell licenses apart by.
    pub key_hint: String,
    pub edition: Edition,
    pub holder_name: String,
    pub holder_email: String,
    pub domain: Option<String>,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub last_checked_at: Option<Timestamp>,
    pub last_checked_host: Option<String>,
    pub last_checked_version: Option<String>,
    /// The last time the key was used on a domain it isn't for, which is how a leaked one shows.
    pub mismatched_at: Option<Timestamp>,
    pub mismatched_host: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What kind of application a license is for, which sets its price.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    /// One organisation's own application.
    Single,
    /// An application with panels that are divided by tenant.
    Saas,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    Active,
    Expired,
    Revoked,
}

impl PandaLicense {
    pub fn standing(&self) -> Standing {
        if self.revoked_at.is_some() {
            Standing::Revoked
        } else if self.ends_at.is_future() {
            Standing::Active
        } else {
            Standing::Expired
        }
    }

    /// Whether `host` is the licensed domain or under it.
    pub fn covers(&self, host: &str) -> bool {
        self.domain.as_deref().is_some_and(|domain| {
            host.strip_suffix(domain)
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
    }
}

/// An RSA key that signs answers about licenses. The package is released with the public halves of
/// the active key and the standby, so the standby can take over without locking anyone out.
#[model]
pub struct PandaSigningKey {
    pub id: u64,
    pub kid: String,
    /// PKCS#8 DER in Base64.
    #[serde(skip)]
    pub private_key: Encrypted<String>,
    /// Absent once the key is replaced.
    pub role: Option<KeyRole>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum KeyRole {
    Active,
    Standby,
}
