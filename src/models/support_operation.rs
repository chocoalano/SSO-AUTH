use laravel::db::Json;
use laravel::model::{model, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A named operation the platform ordered a tenant's application to carry out, and how it went.
/// What was ordered never changes; the row is finished once, with the status of the answer. It
/// holds no token: the `jti` only names the one that was signed.
#[model]
pub struct SupportOperation {
    pub id: u64,
    pub tenant_id: u64,
    pub operator_id: u64,
    pub operation: String,
    pub params: Json<Value>,
    /// What the application checks the order's body against.
    pub params_sha256: String,
    pub ticket: String,
    pub reason: String,
    pub risk: OperationRisk,
    pub approval_id: Option<u64>,
    pub approver_id: Option<u64>,
    pub jti: String,
    pub expires_at: Timestamp,
    pub status: OperationStatus,
    pub http_status: Option<i32>,
    /// The application's own word for why it said no, or `ok`.
    pub outcome_code: Option<String>,
    pub outcome_message: Option<String>,
    #[default]
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,
}

const CODE_LIMIT: usize = 64;
const MESSAGE_LIMIT: usize = 255;

impl SupportOperation {
    /// Ends the order with `status`, in one statement that only takes effect while the row is still
    /// issued, so that of two callers exactly one gets `true`. Asking for `Issued` is a mistake of
    /// the caller and an error.
    pub async fn finish(
        &mut self,
        status: OperationStatus,
        http_status: Option<i32>,
        code: Option<&str>,
        message: Option<&str>,
    ) -> laravel::Result<bool> {
        if status == OperationStatus::Issued {
            return Err(laravel::Error::msg("a support operation cannot be finished as issued"));
        }

        let code = code.map(|code| code.chars().take(CODE_LIMIT).collect::<String>());
        let message = message.map(|message| message.chars().take(MESSAGE_LIMIT).collect::<String>());
        let finished_at = laravel::now().timestamp();
        let moved = update!(SupportOperation::query()
            .filter(SupportOperation::id.eq(self.id) & SupportOperation::status.eq(OperationStatus::Issued)) {
            status,
            http_status,
            outcome_code: code.clone(),
            outcome_message: message.clone(),
            finished_at: Some(finished_at),
        })
        .await?;
        if moved == 0 {
            return Ok(false);
        }

        self.status = status;
        self.http_status = http_status;
        self.outcome_code = code;
        self.outcome_message = message;
        self.finished_at = Some(finished_at);

        Ok(true)
    }

    pub fn is_finished(&self) -> bool {
        self.finished_at.is_some()
    }
}

/// How much harm an operation could do, as the catalog judges it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OperationRisk {
    Low,
    Medium,
    High,
}

impl OperationRisk {
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OperationStatus {
    /// The token is signed; the answer has not come.
    Issued,
    Succeeded,
    /// The application turned it down for a reason of its own: the order was understood.
    Refused,
    /// The application answered with an error of its own.
    Failed,
    /// No answer came, so it may or may not have happened. It is never tried again on its own.
    Unknown,
}

impl OperationStatus {
    pub fn name(self) -> &'static str {
        match self {
            Self::Issued => "issued",
            Self::Succeeded => "succeeded",
            Self::Refused => "refused",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }
}
