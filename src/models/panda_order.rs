use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Edition, InvoiceStatus, User};

/// One payment for a Panda Panel license. Apart from the tenants' invoices: a buyer needs no tenant.
#[model]
pub struct PandaOrder {
    pub id: u64,
    /// Also the order ID that the payment provider knows it by.
    pub number: String,
    pub user_id: Option<u64>,
    /// Absent on a purchase until it is paid.
    pub panda_license_id: Option<u64>,
    /// The refund that is giving this payment back, from when the operator starts on it.
    pub panda_refund_id: Option<u64>,
    /// The terms the buyer accepted with it.
    pub panda_terms_id: u64,
    pub kind: OrderKind,
    pub status: InvoiceStatus,
    pub edition: Edition,
    pub domain: Option<String>,
    /// Zero on an upgrade, which adds no time.
    pub months: i64,
    pub monthly_amount: i64,
    pub amount: i64,
    /// When the license ended as an upgrade was priced, since it is worth something else once that moves.
    pub license_ends_at: Option<Timestamp>,
    pub buyer_name: String,
    pub buyer_email: String,
    /// Paid with Midtrans' play money.
    pub sandbox: bool,
    pub redirect_url: Option<String>,
    pub payment_type: Option<String>,
    pub paid_at: Option<Timestamp>,
    /// What Midtrans says has gone back to the buyer so far.
    #[default]
    pub returned_amount: i64,
    /// Why the operator has to look at it, until they have.
    pub review: Option<Review>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl PandaOrder {
    /// Why the operator has to look at it, unless a refund already deals with it.
    pub fn open_review(&self) -> Option<Review> {
        self.review.filter(|_| self.panda_refund_id.is_none())
    }

    /// What is left of the payment.
    pub fn kept(&self) -> i64 {
        self.amount - self.returned_amount
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OrderKind {
    Purchase,
    Renewal,
    Upgrade,
}

/// What kept a payment from being applied, or what happened to it afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    /// Midtrans was paid another amount, or another merchant.
    Mismatched,
    /// The buyer already had a running license for the domain.
    Duplicate,
    /// The license is no longer what the order was priced for.
    Changed,
    Revoked,
    /// The license is being refunded.
    Refunding,
    /// Money went back without a refund here.
    Reversed,
}

/// The terms as somebody accepted them, kept word for word.
#[model]
pub struct PandaTerms {
    pub id: u64,
    pub hash: String,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct PandaOrderPolicy;

#[policy]
impl PandaOrderPolicy {
    pub fn manage(user: &User, order: &PandaOrder) -> Access {
        if order.user_id == Some(user.id) {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}
