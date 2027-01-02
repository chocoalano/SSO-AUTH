use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::cache;
use laravel::http::client;
use laravel::time::ToSpan;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use serde_json::Value;

use crate::SsoConfig;

/// Clocks differ by a little. More than this and a token is refused.
const SKEW: i64 = 60;
/// The platform signs again when it retries, so a token this old was not sent just now.
const MAX_AGE: i64 = 15 * 60;
const KEYS: &str = "sso_sas:keys";
const REFETCHED: &str = "sso_sas:keys:refetched";

/// The claims of a token the platform signed for this application's client `client_id`, or `None`
/// when it did not: a forged or damaged token, one for another client, or one from long ago.
pub async fn verify(token: &str, config: &SsoConfig, client_id: &str) -> laravel::Result<Option<Value>> {
    let Some((_, claims)) = signed(token, config).await? else {
        return Ok(None);
    };

    Ok(is_for_us(&claims, config, client_id).then_some(claims))
}

/// What a token must be to be accepted by [`verify_signed`].
#[derive(Clone, Copy, Debug)]
pub struct Expect {
    /// The `typ` of the token's header, compared exactly.
    pub typ: &'static str,
    /// The longest a token may live, from `iat` to `exp`.
    pub longest_life_seconds: i64,
}

/// How far ahead of our clock a token may say it was issued.
const AHEAD: i64 = 30;

/// The claims of a token of the type `expect.typ` that the platform signed for this application's
/// company client, or `None`. Stricter than [`verify`], which it must never be replaced by for a
/// token that orders a change: the type is checked, `exp` is required and allows no leeway, and
/// the token may live only as long as `expect` says.
pub async fn verify_signed(token: &str, config: &SsoConfig, expect: &Expect) -> laravel::Result<Option<Value>> {
    let Some((header, claims)) = signed(token, config).await? else {
        return Ok(None);
    };
    if header["typ"] != expect.typ {
        return reject("it is not of the expected type");
    }
    if !is_strictly_ours(&claims, config, expect) {
        return Ok(None);
    }

    Ok(Some(claims))
}

/// The header and claims of a token whose signature the platform's published key checks.
async fn signed(token: &str, config: &SsoConfig) -> laravel::Result<Option<(Value, Value)>> {
    let Some(parts) = Parts::of(token) else {
        return reject_signed("it is not a JWT");
    };
    let Some(header) = parts.header() else {
        return reject_signed("its header cannot be read");
    };
    // Never trust the token to name its own algorithm: `none` and shared-secret ones are the classic forgeries.
    if header["alg"] != "RS256" {
        return reject_signed("it is not signed with RS256");
    }
    let Some(kid) = header["kid"].as_str() else {
        return reject_signed("it names no key");
    };
    let Some(key) = key(kid, config).await? else {
        return reject_signed("the platform does not publish its key");
    };
    if !parts.signed_by(&key) {
        return reject_signed("its signature does not match");
    }
    let Some(claims) = parts.claims() else {
        return reject_signed("its claims cannot be read");
    };

    Ok(Some((header, claims)))
}

fn is_strictly_ours(claims: &Value, config: &SsoConfig, expect: &Expect) -> bool {
    let now = laravel::now().timestamp().as_second();
    let (issued, expires) = (claims["iat"].as_i64(), claims["exp"].as_i64());

    let right_issuer = claims["iss"]
        .as_str()
        .is_some_and(|iss| iss.trim_end_matches('/') == config.base());
    let right_audience = match &claims["aud"] {
        Value::String(aud) => *aud == config.client_id,
        Value::Array(auds) => auds.iter().any(|aud| *aud == config.client_id),
        _ => false,
    };
    let not_from_the_future = issued.is_some_and(|iat| iat <= now + AHEAD);
    let unexpired = expires.is_some_and(|exp| exp > now);
    let short_lived =
        matches!((issued, expires), (Some(iat), Some(exp)) if exp > iat && exp - iat <= expect.longest_life_seconds);

    let ours = right_issuer && right_audience && not_from_the_future && unexpired && short_lived;
    if !ours {
        tracing::warn!(
            issuer = right_issuer,
            audience = right_audience,
            not_from_the_future,
            unexpired,
            short_lived,
            "refused a signed order from the SSO platform"
        );
    }

    ours
}

fn is_for_us(claims: &Value, config: &SsoConfig, client_id: &str) -> bool {
    let now = laravel::now().timestamp().as_second();
    let issued = claims["iat"].as_i64();

    let right_issuer = claims["iss"]
        .as_str()
        .is_some_and(|iss| iss.trim_end_matches('/') == config.base());
    let right_audience = match &claims["aud"] {
        Value::String(aud) => aud == client_id,
        Value::Array(auds) => auds.iter().any(|aud| aud == client_id),
        _ => false,
    };
    let fresh = issued.is_some_and(|iat| iat <= now + SKEW && iat >= now - MAX_AGE);
    let unexpired = claims["exp"].as_i64().is_none_or(|exp| exp >= now - SKEW);

    let ours = right_issuer && right_audience && fresh && unexpired;
    if !ours {
        tracing::warn!(
            issuer = right_issuer,
            audience = right_audience,
            fresh,
            unexpired,
            "refused a token from the SSO platform"
        );
    }

    ours
}

fn reject(why: &str) -> laravel::Result<Option<Value>> {
    tracing::warn!("refused a token from the SSO platform: {why}");

    Ok(None)
}

fn reject_signed(why: &str) -> laravel::Result<Option<(Value, Value)>> {
    tracing::warn!("refused a token from the SSO platform: {why}");

    Ok(None)
}

struct Parts<'a> {
    header: &'a str,
    claims: &'a str,
    signature: &'a str,
}

impl<'a> Parts<'a> {
    fn of(token: &'a str) -> Option<Self> {
        let mut parts = token.split('.');

        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(header), Some(claims), Some(signature), None) => Some(Self {
                header,
                claims,
                signature,
            }),
            _ => None,
        }
    }

    fn header(&self) -> Option<Value> {
        json(self.header)
    }

    fn claims(&self) -> Option<Value> {
        json(self.claims)
    }

    fn signed_by(&self, key: &Value) -> bool {
        let (Some(n), Some(e), Ok(signature)) = (
            decode(key["n"].as_str()),
            decode(key["e"].as_str()),
            URL_SAFE_NO_PAD.decode(self.signature),
        ) else {
            return false;
        };
        let message = format!("{}.{}", self.header, self.claims);

        RsaPublicKeyComponents { n, e }
            .verify(&RSA_PKCS1_2048_8192_SHA256, message.as_bytes(), &signature)
            .is_ok()
    }
}

fn json(part: &str) -> Option<Value> {
    URL_SAFE_NO_PAD
        .decode(part)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

fn decode(part: Option<&str>) -> Option<Vec<u8>> {
    part.and_then(|part| URL_SAFE_NO_PAD.decode(part).ok())
}

/// The platform's public key with this `kid`. Keys are kept for five minutes at most, so one the
/// platform withdrew stops being trusted quickly, and fetched again at once when a token names
/// one we have not seen, so a rotation costs nothing.
async fn key(kid: &str, config: &SsoConfig) -> laravel::Result<Option<Value>> {
    if let Some(known) = published(kid, cache::get::<Value>(KEYS).await?) {
        return Ok(Some(known));
    }
    // Anyone can send a token that names a key that does not exist. Ask the platform about it only now and then.
    if !cache::add(REFETCHED, true, 10_i64.seconds()).await? {
        return Ok(None);
    }

    let response = client::get(format!("{}/.well-known/jwks.json", config.base()))
        .ensure_successful()
        .await?;
    let keys: Value = response.json()?;
    cache::put(KEYS, &keys, 5_i64.minutes()).await?;

    Ok(published(kid, Some(keys)))
}

fn published(kid: &str, keys: Option<Value>) -> Option<Value> {
    keys?["keys"]
        .as_array()?
        .iter()
        .find(|key| key["kid"] == kid && key["kty"] == "RSA")
        .cloned()
}
