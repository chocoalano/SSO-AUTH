use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// One person's reading of one tenant's database, for a ticket and a reason. It only ever changes
/// by being closed, once.
#[model]
pub struct SupportSession {
    pub id: u64,
    pub tenant_id: u64,
    pub operator_id: u64,
    pub ticket: String,
    pub reason: String,
    pub mode: SupportMode,
    #[default]
    pub opened_at: Timestamp,
    pub expires_at: Timestamp,
    pub closed_at: Option<Timestamp>,
    pub closed_by: Option<ClosedBy>,
}

impl SupportSession {
    pub fn is_closed(&self) -> bool {
        self.closed_at.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SupportMode {
    /// Reads what is not sensitive.
    Ro,
    /// Reads sensitive columns too, for a stated reason.
    Pii,
}

impl SupportMode {
    /// The name the support role and the login of this mode end with.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ro => "ro",
            Self::Pii => "pii",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ClosedBy {
    Operator,
    /// The time ran out.
    Expiry,
    Admin,
}
