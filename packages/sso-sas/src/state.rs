use laravel::cache;
use laravel::crypt;
use laravel::session::Session;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

use crate::{Audience, Tenant};

/// What a browser session keeps: which grant is its own. The tokens are not here: two requests of
/// one session would each read the same refresh token, and the platform allows one use of each.
const SESSION: &str = "sso_sas";

/// Notices are kept as long as a session might still be open, though a session this old would
/// have been caught by the platform already.
const NOTICE_DAYS: i64 = 7;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Link {
    pub grant: String,
    pub sub: String,
    /// Sessions that signed in before there were two clients went through the company's.
    #[serde(default = "company")]
    pub audience: Audience,
    pub signed_in_at: i64,
}

fn company() -> Audience {
    Audience::Company
}

impl Link {
    pub fn of(session: &Session) -> Option<Self> {
        session.get(SESSION)
    }

    pub fn put(&self, session: &Session) {
        session.put(SESSION, self);
    }

    pub fn forget(session: &Session) {
        session.forget(SESSION);
    }
}

/// What the platform last told us about one sign-in, kept in the cache where every request sees it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Grant {
    pub sub: String,
    /// The access and refresh tokens, encrypted.
    pub tokens: String,
    pub expires_at: Option<i64>,
    pub checked_at: i64,
    /// The newest `changed` marker this sign-in has caught up with.
    pub synced: i64,
    pub tenants: Vec<Tenant>,
}

#[derive(Serialize, Deserialize)]
struct Tokens {
    access: String,
    refresh: Option<String>,
}

/// Tokens the platform just issued.
pub(crate) struct Fresh<'a> {
    pub access: &'a str,
    pub refresh: Option<&'a str>,
    pub expires_at: Option<i64>,
}

impl Grant {
    pub fn new(sub: String, tokens: Fresh<'_>, tenants: Vec<Tenant>, now: i64) -> laravel::Result<Self> {
        let mut grant = Self {
            sub,
            tokens: String::new(),
            expires_at: None,
            checked_at: now,
            synced: stamp(),
            tenants,
        };
        grant.use_tokens(tokens)?;

        Ok(grant)
    }

    pub fn use_tokens(&mut self, fresh: Fresh<'_>) -> laravel::Result<()> {
        let tokens = Tokens {
            access: fresh.access.to_owned(),
            refresh: fresh.refresh.map(str::to_owned),
        };
        self.tokens = crypt::encrypt_string(&serde_json::to_string(&tokens)?)?;
        self.expires_at = fresh.expires_at;

        Ok(())
    }

    pub fn access(&self) -> laravel::Result<String> {
        Ok(self.read()?.access)
    }

    pub fn refresh(&self) -> laravel::Result<Option<String>> {
        Ok(self.read()?.refresh)
    }

    fn read(&self) -> laravel::Result<Tokens> {
        Ok(serde_json::from_str(&crypt::decrypt_string(&self.tokens)?)?)
    }

    pub async fn load(id: &str) -> laravel::Result<Option<Self>> {
        cache::get(&grant_key(id)).await
    }

    pub async fn save(&self, id: &str) -> laravel::Result<()> {
        cache::put(&grant_key(id), self, 30_i64.days()).await
    }

    pub async fn drop(id: &str) -> laravel::Result<()> {
        cache::forget(&grant_key(id)).await.map(|_| ())
    }
}

fn grant_key(id: &str) -> String {
    format!("sso_sas:grant:{id}")
}

/// Everything signed in as this person before now is over.
pub(crate) async fn revoke(sub: &str, now: i64) -> laravel::Result<()> {
    cache::put(&account_key(REVOKED, sub), now, NOTICE_DAYS.days()).await
}

/// Everything signed in as this person through one client before now is over: they lost their
/// access to it, not their account.
pub(crate) async fn revoke_access(sub: &str, audience: Audience, now: i64) -> laravel::Result<()> {
    cache::put(&access_key(REVOKED, sub, audience), now, NOTICE_DAYS.days()).await
}

pub(crate) async fn revoked_at(sub: &str, audience: Audience) -> laravel::Result<Option<i64>> {
    newest(REVOKED, sub, audience).await
}

/// Their name or email changed: ask the platform again on their next request.
pub(crate) async fn mark_changed(sub: &str) -> laravel::Result<()> {
    cache::put(&account_key(CHANGED, sub), stamp(), NOTICE_DAYS.days()).await
}

/// Their access through one client changed: ask the platform again on their next request there.
pub(crate) async fn mark_access_changed(sub: &str, audience: Audience) -> laravel::Result<()> {
    cache::put(&access_key(CHANGED, sub, audience), stamp(), NOTICE_DAYS.days()).await
}

/// Milliseconds, so a change that comes in the same second as a check is still seen as newer.
fn stamp() -> i64 {
    laravel::now().timestamp().as_millisecond()
}

pub(crate) async fn changed_at(sub: &str, audience: Audience) -> laravel::Result<Option<i64>> {
    newest(CHANGED, sub, audience).await
}

const REVOKED: &str = "revoked";
const CHANGED: &str = "changed";

/// The newest notice of a kind for the sign-ins of this person through this client: one about
/// their account, which every client hears, or one about their access to this client.
async fn newest(kind: &str, sub: &str, audience: Audience) -> laravel::Result<Option<i64>> {
    let account: Option<i64> = cache::get(&account_key(kind, sub)).await?;
    let access: Option<i64> = cache::get(&access_key(kind, sub, audience)).await?;

    Ok(account.max(access))
}

fn account_key(kind: &str, sub: &str) -> String {
    format!("sso_sas:{kind}:{sub}")
}

fn access_key(kind: &str, sub: &str, audience: Audience) -> String {
    format!("sso_sas:access:{kind}:{}:{sub}", audience.provider())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Link;
    use crate::Audience;

    #[test]
    fn a_session_signed_in_before_there_were_two_clients_is_a_company_one() {
        let link: Link = serde_json::from_value(json!({ "grant": "g", "sub": "sub-sari", "signed_in_at": 1 }))
            .expect("the session still reads");

        assert_eq!(link.audience, Audience::Company);
    }
}
