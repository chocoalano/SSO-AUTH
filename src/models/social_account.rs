use laravel::model::model;
use laravel::time::Timestamp;

/// A provider account that can sign in as a user.
#[model]
pub struct SocialAccount {
    pub id: u64,
    pub user_id: u64,
    pub provider: String,
    /// The provider's own ID for the person, which stays the same when their email changes.
    pub provider_user_id: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
