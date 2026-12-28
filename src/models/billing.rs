use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// What an application costs per month, in rupiah. An application without one is free.
#[model]
pub struct AppPrice {
    pub id: u64,
    pub app_code: String,
    pub monthly_amount: i64,
    /// Usage an application may meter out each month; only applications with a billing page need it.
    pub monthly_credits: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// How far a tenant has paid for an application.
#[model]
pub struct Subscription {
    pub id: u64,
    pub tenant_id: u64,
    pub app_code: String,
    pub ends_at: Timestamp,
    pub anchored_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One paid stretch, with the quota that was bought for it.
#[model]
pub struct SubscriptionPeriod {
    pub id: u64,
    pub tenant_id: u64,
    pub app_code: String,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub monthly_credits: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Invoice {
    pub id: u64,
    pub tenant_id: u64,
    /// Also the order ID that the payment provider knows it by.
    pub number: String,
    pub status: InvoiceStatus,
    pub app_code: Option<String>,
    pub months: i64,
    pub amount: i64,
    pub redirect_url: Option<String>,
    /// Where the payment page sends the customer back to, when an application opened it.
    pub return_url: Option<String>,
    pub payment_type: Option<String>,
    pub paid_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct InvoiceLine {
    pub id: u64,
    pub invoice_id: u64,
    pub app_code: String,
    pub monthly_amount: i64,
    pub monthly_credits: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceStatus {
    Pending,
    Paid,
    Failed,
    Expired,
    Refunded,
}
