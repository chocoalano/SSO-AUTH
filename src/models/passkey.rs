use laravel::model::model;
use laravel::time::Timestamp;

/// A key kept on someone's device that signs them in. Only its public half is stored.
#[model]
pub struct Passkey {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    #[serde(skip)]
    pub credential_id: String,
    /// SubjectPublicKeyInfo DER in Base64 URL.
    #[serde(skip)]
    pub public_key: String,
    /// The COSE identifier: -7 for ES256, -257 for RS256.
    pub algorithm: i64,
    /// Counts uses on keys that keep count; going backwards means there is a copy.
    pub sign_count: i64,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
