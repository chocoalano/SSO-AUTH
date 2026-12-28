use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::time::Timestamp;

/// An RSA key that signs what ESAS tells other applications. The newest one signs; older ones stay
/// published until nothing signed with them can still be valid.
#[model]
pub struct SigningKey {
    pub id: u64,
    pub kid: String,
    /// PKCS#8 DER in Base64.
    #[serde(skip)]
    pub private_key: Encrypted<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
