use std::fmt;

use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Billing {
    /// While off, nothing is charged for and nothing is held back for lack of payment.
    #[env("BILLING_PAYMENTS_ENABLED", default = false)]
    pub payments_enabled: bool,
    #[env("PAYMENT_PROVIDER", default = "midtrans")]
    pub provider: String,
}

#[derive(Clone, Section)]
pub struct Midtrans {
    #[env("MIDTRANS_SERVER_KEY")]
    pub server_key: Option<String>,
    /// For Snap's popup. The redirect to Midtrans' own page doesn't need it.
    #[env("MIDTRANS_CLIENT_KEY")]
    pub client_key: Option<String>,
    #[env("MIDTRANS_IS_PRODUCTION", default = false)]
    pub is_production: bool,
    /// The merchant ID. When set, payments to any other merchant are ignored.
    #[env("MIDTRANS_MERCHANT")]
    pub merchant: Option<String>,
}

impl fmt::Debug for Midtrans {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Midtrans")
            .field("is_production", &self.is_production)
            .field("merchant", &self.merchant)
            .finish_non_exhaustive()
    }
}
