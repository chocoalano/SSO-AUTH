use std::fmt;

use laravel::config::Section;

use crate::Audience;

/// The platform this application signs in with, read from the environment.
#[derive(Clone, Section)]
pub struct SsoConfig {
    /// The platform's address, such as `https://sso.example.com`.
    #[env("SSO_SAS_URL", required)]
    pub url: String,
    #[env("SSO_SAS_CLIENT_ID", required)]
    pub client_id: String,
    #[env("SSO_SAS_CLIENT_SECRET", required)]
    pub client_secret: String,
    /// How often, at most, a signed-in person's access is asked of the platform again.
    #[env("SSO_SAS_CHECK_SECONDS", default = 60)]
    pub check_seconds: i64,
    /// Where someone goes after signing in, when no page was waiting for them.
    #[env("SSO_SAS_HOME", default = "/")]
    pub home: String,
    /// Where the platform sends someone back to after they sign out. Register it there too.
    #[env("SSO_SAS_LOGOUT_REDIRECT", default = "/")]
    pub logout_redirect: String,
    /// Development only: lets the platform's address be `http` on a private network (such as
    /// `http://192.168.1.20:8000`), so that other devices on it can sign in. Never for production.
    #[env("SSO_SAS_ALLOW_LAN_HTTP", default = false)]
    pub allow_lan_http: bool,
    /// Development only: the one public address that may be `http`, written exactly as `SSO_SAS_URL`, for a
    /// platform without a certificate yet. Passwords, the client secret and tokens then cross the internet
    /// readable to anyone on the way. Never for production.
    #[env("SSO_SAS_PLAIN_HTTP")]
    pub plain_http: Option<String>,
    /// The second client, which candidates sign in through, on the same platform. Only for an
    /// application that registers the package `with_candidates`: until both are set, its door is shut.
    #[env("SSO_CANDIDATE_CLIENT_ID")]
    pub candidate_client_id: Option<String>,
    #[env("SSO_CANDIDATE_CLIENT_SECRET")]
    pub candidate_client_secret: Option<String>,
    #[env("SSO_CANDIDATE_HOME", default = "/")]
    pub candidate_home: String,
    #[env("SSO_CANDIDATE_LOGOUT_REDIRECT", default = "/")]
    pub candidate_logout_redirect: String,
}

/// How this application is registered at the platform as one of its clients.
pub(crate) struct Client<'a> {
    pub id: &'a str,
    pub secret: &'a str,
    pub home: &'a str,
    pub logout_redirect: &'a str,
}

impl SsoConfig {
    /// The platform's address without a trailing slash.
    pub fn base(&self) -> &str {
        self.url.trim_end_matches('/')
    }

    /// The client of this audience, or `None` for the candidates' when it is not set up.
    pub(crate) fn client(&self, audience: Audience) -> Option<Client<'_>> {
        match audience {
            Audience::Company => Some(Client {
                id: &self.client_id,
                secret: &self.client_secret,
                home: &self.home,
                logout_redirect: &self.logout_redirect,
            }),
            Audience::Candidate => Some(Client {
                id: self.candidate_client_id.as_deref()?,
                secret: self.candidate_client_secret.as_deref()?,
                home: &self.candidate_home,
                logout_redirect: &self.candidate_logout_redirect,
            }),
        }
    }

    /// The client behind a door, or the plain `404` that social login answers for a provider
    /// without credentials, so that visitors do not learn how the application is set up.
    pub(crate) fn door(&self, audience: Audience) -> laravel::Result<Client<'_>> {
        self.client(audience).ok_or_else(|| laravel::abort(404))
    }

    /// The platform asks applications to check access at least once a minute.
    pub fn interval(&self) -> i64 {
        self.check_seconds.clamp(1, 60)
    }
}

impl fmt::Debug for SsoConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SsoConfig")
            .field("url", &self.url)
            .field("client_id", &self.client_id)
            .field("client_secret", &"[redacted]")
            .field("check_seconds", &self.check_seconds)
            .field("allow_lan_http", &self.allow_lan_http)
            .field("plain_http", &self.plain_http)
            .field("candidate_client_id", &self.candidate_client_id)
            .field("candidate_client_secret", &"[redacted]")
            .finish_non_exhaustive()
    }
}
