use laravel::model::model;
use laravel::time::Timestamp;

/// One attempt at telling an application something.
#[model]
pub struct NotificationDelivery {
    pub id: u64,
    pub oauth_client_id: u64,
    /// The user's `sub`.
    pub subject: String,
    pub event: String,
    pub delivered: bool,
    pub error: Option<String>,
    #[default]
    pub created_at: Timestamp,
}
