use laravel::model::{model, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// A change to a tenant's data that someone proposed, and how far it has come: previewed, decided
/// about by a second person, carried out or not. What was proposed never changes; the database
/// refuses anything but a move along `ChangeStatus::can_move_to`. The preview itself is not kept
/// here, only its size and its hash.
#[model]
pub struct SupportChangeRequest {
    pub id: u64,
    pub session_id: u64,
    pub proposer_id: u64,
    pub approver_id: Option<u64>,
    /// The statement as it was proposed.
    pub sql: String,
    pub kind: ChangeKind,
    pub table_name: String,
    pub rows_planned: Option<i32>,
    /// What the second person saw, and what the execution must reproduce.
    pub preview_hash: Option<String>,
    #[default]
    pub needs_admin: bool,
    pub status: ChangeStatus,
    /// Why it did not happen, in words that quote no value of the tenant's.
    pub failure: Option<String>,
    /// Why it was turned down.
    pub decision_note: Option<String>,
    pub expires_at: Timestamp,
    pub decided_at: Option<Timestamp>,
    pub executed_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
}

impl SupportChangeRequest {
    /// Moves the request from `from` to `to`, together with whatever the move records (the
    /// decision, the preview, the failure) as it stands on this value. The move happens only if the
    /// request is still in `from`, in one statement, so of two callers racing for the same move
    /// exactly one gets `true`.
    ///
    /// Asking for a move the machine does not have is a mistake of the caller and an error.
    pub async fn advance(&mut self, from: ChangeStatus, to: ChangeStatus) -> laravel::Result<bool> {
        if !from.can_move_to(to) {
            return Err(laravel::Error::msg(format!(
                "a support change cannot go from {from:?} to {to:?}"
            )));
        }

        let moved = update!(SupportChangeRequest::query()
            .filter(SupportChangeRequest::id.eq(self.id) & SupportChangeRequest::status.eq(from)) {
            status: to,
            approver_id: self.approver_id,
            rows_planned: self.rows_planned,
            preview_hash: self.preview_hash.clone(),
            needs_admin: self.needs_admin,
            failure: self.failure.clone(),
            decision_note: self.decision_note.clone(),
            decided_at: self.decided_at,
            executed_at: self.executed_at,
        })
        .await?;
        if moved == 0 {
            return Ok(false);
        }

        self.status = to;

        Ok(true)
    }

    /// Whether the time to approve it or carry it out has run out.
    pub fn is_stale(&self) -> bool {
        self.expires_at <= laravel::now().timestamp()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Insert,
    Update,
    Delete,
}

impl ChangeKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Insert => "insert",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ChangeStatus {
    Proposed,
    /// The dry run is going on.
    Previewing,
    /// The dry run is done and waits for a second person.
    Previewed,
    Approved,
    Rejected,
    Executing,
    Executed,
    Failed,
    Expired,
    Cancelled,
}

impl ChangeStatus {
    /// The moves a request has. The table's own trigger has the same list.
    pub fn can_move_to(self, to: ChangeStatus) -> bool {
        use ChangeStatus::*;

        match self {
            Proposed => matches!(to, Previewing | Failed | Expired | Cancelled),
            Previewing => matches!(to, Previewed | Failed | Expired | Cancelled),
            Previewed => matches!(to, Approved | Rejected | Failed | Expired | Cancelled),
            Approved => matches!(to, Executing | Failed | Expired | Cancelled),
            Executing => matches!(to, Executed | Failed),
            Rejected | Executed | Failed | Expired | Cancelled => false,
        }
    }

    /// Nothing more happens to it.
    pub fn is_over(self) -> bool {
        use ChangeStatus::*;

        matches!(self, Rejected | Executed | Failed | Expired | Cancelled)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Previewing => "previewing",
            Self::Previewed => "previewed",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Executing => "executing",
            Self::Executed => "executed",
            Self::Failed => "failed",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
        }
    }
}
