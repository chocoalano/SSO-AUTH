use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// A buyer asking for their money back, which ends the license.
#[model]
pub struct PandaRefund {
    pub id: u64,
    pub panda_license_id: u64,
    pub user_id: Option<u64>,
    pub buyer_email: String,
    /// Within the days in which no reason is needed, so it can't be turned down.
    pub by_right: bool,
    pub reason: Option<String>,
    /// The bank account to send the money to, as JSON, until the refund is settled.
    #[serde(skip)]
    pub destination: Option<Encrypted<String>>,
    pub status: RefundStatus,
    /// What is owed once the operator starts sending it, then what was sent.
    pub amount: Option<i64>,
    /// What the operator told the buyer.
    pub note: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RefundStatus {
    /// The buyer can still take it back.
    Requested,
    /// The money may be on its way, so only the operator can change it.
    Processing,
    Completed,
    Rejected,
    Withdrawn,
}

impl RefundStatus {
    pub fn is_open(self) -> bool {
        matches!(self, RefundStatus::Requested | RefundStatus::Processing)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BankAccount {
    pub bank: String,
    pub number: String,
    pub holder: String,
}
