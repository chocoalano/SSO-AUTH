use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// What happened to a session, as the platform records it. It is written once and never changes.
#[model]
pub struct SupportEvent {
    pub id: u64,
    pub session_id: u64,
    pub kind: SupportEventKind,
    pub detail: Option<String>,
    /// The proposed change this is about, when it is about one.
    pub change_request_id: Option<u64>,
    #[default]
    pub created_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SupportEventKind {
    Opened,
    Closed,
    Expired,
    /// A statement read sensitive columns.
    Unmasked,
    ChangeProposed,
    ChangePreviewed,
    ChangeApproved,
    ChangeRejected,
    ChangeCancelled,
    ChangeCommitted,
    ChangeFailed,
    /// Someone other than the proposer read what a change would do. Only the platform keeps this.
    PreviewSeen,
}

impl SupportEventKind {
    /// The word the platform's log and the tenant's own log both keep it under.
    pub fn name(self) -> &'static str {
        match self {
            Self::Opened => "opened",
            Self::Closed => "closed",
            Self::Expired => "expired",
            Self::Unmasked => "unmasked",
            Self::ChangeProposed => "change_proposed",
            Self::ChangePreviewed => "change_previewed",
            Self::ChangeApproved => "change_approved",
            Self::ChangeRejected => "change_rejected",
            Self::ChangeCancelled => "change_cancelled",
            Self::ChangeCommitted => "change_committed",
            Self::ChangeFailed => "change_failed",
            Self::PreviewSeen => "preview_seen",
        }
    }
}
