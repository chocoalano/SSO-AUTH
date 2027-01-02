use laravel::db::Json;
use laravel::model::{model, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::OperationRisk;

/// A request for a second person to agree to one named operation on one tenant with one exact set of
/// parameters, and how far it has come: decided about, used or not. What was asked never changes; the
/// database refuses anything but a move along `ApprovalStatus::can_move_to`. It holds no token.
#[model]
pub struct SupportOperationApproval {
    pub id: u64,
    pub tenant_id: u64,
    pub requester_id: u64,
    pub approver_id: Option<u64>,
    pub operation: String,
    /// What the second person sees, exactly as the order will carry it.
    pub params: Json<Value>,
    /// What the agreement is bound to, and what the application checks the order against.
    pub params_sha256: String,
    pub ticket: String,
    pub reason: String,
    pub risk: OperationRisk,
    pub status: ApprovalStatus,
    /// Why it was turned down.
    pub decision_note: Option<String>,
    pub expires_at: Timestamp,
    pub decided_at: Option<Timestamp>,
    pub used_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
}

impl SupportOperationApproval {
    /// Moves the request from `from` to `to`, together with whatever the move records (the decision,
    /// the use) as it stands on this value. The move happens only if the request is still in `from`,
    /// in one statement, so of two callers racing for the same move exactly one gets `true`.
    ///
    /// Asking for a move the machine does not have is a mistake of the caller and an error.
    pub async fn advance(&mut self, from: ApprovalStatus, to: ApprovalStatus) -> laravel::Result<bool> {
        if !from.can_move_to(to) {
            return Err(laravel::Error::msg(format!(
                "a support approval cannot go from {from:?} to {to:?}"
            )));
        }

        let moved = update!(SupportOperationApproval::query()
            .filter(SupportOperationApproval::id.eq(self.id) & SupportOperationApproval::status.eq(from)) {
            status: to,
            approver_id: self.approver_id,
            decision_note: self.decision_note.clone(),
            decided_at: self.decided_at,
            used_at: self.used_at,
        })
        .await?;
        if moved == 0 {
            return Ok(false);
        }

        self.status = to;

        Ok(true)
    }

    /// Whether the time to decide about it or to use it has run out.
    pub fn is_stale(&self) -> bool {
        self.expires_at <= laravel::now().timestamp()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    /// Waits for a second person.
    Pending,
    /// Agreed to, and not yet used.
    Approved,
    Rejected,
    Cancelled,
    Expired,
    /// An order was signed on it, whatever came of the call.
    Used,
}

impl ApprovalStatus {
    /// The moves a request has. The table's own trigger has the same list.
    pub fn can_move_to(self, to: ApprovalStatus) -> bool {
        use ApprovalStatus::*;

        match self {
            Pending => matches!(to, Approved | Rejected | Cancelled | Expired),
            Approved => matches!(to, Used | Cancelled | Expired),
            Rejected | Cancelled | Expired | Used => false,
        }
    }

    /// Nothing more happens to it.
    pub fn is_over(self) -> bool {
        use ApprovalStatus::*;

        matches!(self, Rejected | Cancelled | Expired | Used)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
            Self::Used => "used",
        }
    }
}
