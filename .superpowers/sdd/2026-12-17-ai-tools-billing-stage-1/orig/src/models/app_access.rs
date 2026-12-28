use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GrantKind {
    Grant,
    Revoke,
}

/// What an application did about someone's access in a tenant. A `Grant` with neither
/// `applied_at` nor `withdrawn_at` is still waiting for its invitation to be accepted.
#[model]
pub struct AppAccessGrant {
    pub id: u64,
    pub tenant_id: u64,
    /// Gone once the invitation is cancelled or the member removed.
    pub membership_id: Option<u64>,
    pub email: String,
    /// What the application calls them, to fill in the activation form.
    pub name: String,
    pub app_code: String,
    pub oauth_client_id: u64,
    pub actor_user_id: Option<u64>,
    pub kind: GrantKind,
    /// The application made the membership, so cleaning up may take it away.
    #[default]
    pub created_membership: bool,
    pub applied_at: Option<Timestamp>,
    pub withdrawn_at: Option<Timestamp>,
    /// When the last mail about it went out.
    pub notified_at: Option<Timestamp>,
    /// When the tenant's managers were told.
    pub reported_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
