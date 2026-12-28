use laravel::model::model;
use laravel::time::{Dates, Timestamp};

/// An application that signs its users in through ESAS.
#[model]
pub struct OauthClient {
    pub id: u64,
    pub client_id: String,
    pub name: String,
    /// Absent for public clients, which prove themselves with PKCE alone.
    #[serde(skip)]
    pub secret_hash: Option<String>,
    /// The secret just replaced, which keeps working while the application changes over.
    #[serde(skip)]
    pub previous_secret_hash: Option<String>,
    pub previous_secret_expires_at: Option<Timestamp>,
    pub secret_rotated_at: Option<Timestamp>,
    /// One URI per line.
    pub redirect_uris: String,
    pub post_logout_redirect_uri: Option<String>,
    /// Set when only tenants that activated this application may use it.
    pub app_code: Option<String>,
    pub launch_url: Option<String>,
    /// Switched off by the platform: nobody signs in through it and its tokens stop working.
    pub disabled_at: Option<Timestamp>,
    /// Where to say the user's session here should end.
    pub backchannel_logout_uri: Option<String>,
    /// Where to say the account changed, was suspended or was deleted.
    pub events_uri: Option<String>,
    /// The application shows the tenant's billing itself, so its owners can still get in to pay.
    pub billing_page: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl OauthClient {
    pub fn accepts_secret_hash(&self, hash: &str) -> bool {
        self.secret_hash.as_deref() == Some(hash)
            || self.previous_secret_hash.as_deref() == Some(hash)
                && self
                    .previous_secret_expires_at
                    .is_some_and(|expires| expires.is_future())
    }

    pub fn allows_redirect_to(&self, uri: &str) -> bool {
        self.redirect_uris.lines().any(|allowed| allowed == uri)
    }
}

#[model]
pub struct OauthCode {
    pub id: u64,
    #[serde(skip)]
    pub code_hash: String,
    pub oauth_client_id: u64,
    pub user_id: u64,
    pub redirect_uri: String,
    pub code_challenge: String,
    pub scope: Option<String>,
    pub nonce: Option<String>,
    /// When the person signed in, in Unix seconds.
    pub auth_time: Option<i64>,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct OauthToken {
    pub id: u64,
    pub oauth_client_id: u64,
    pub user_id: u64,
    #[serde(skip)]
    pub access_token_hash: String,
    pub access_expires_at: Timestamp,
    #[serde(skip)]
    pub refresh_token_hash: String,
    pub refresh_expires_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    /// Set when the refresh token was traded for a new pair, so presenting it again means it leaked.
    pub rotated_at: Option<Timestamp>,
    pub scope: Option<String>,
    pub auth_time: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A user has signed in to the application at some point.
#[model]
pub struct OauthConnection {
    pub id: u64,
    pub user_id: u64,
    pub oauth_client_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
