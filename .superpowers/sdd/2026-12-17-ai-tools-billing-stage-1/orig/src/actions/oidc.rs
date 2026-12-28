//! OpenID Connect on top of the OAuth flow: signed statements about who signed in.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use laravel::model::create;
use laravel::prelude::*;
use laravel::{str, task};
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RSA_PKCS1_SHA256, RsaKeyPair, RsaPublicKeyComponents};
use rsa::RsaPrivateKey;
use rsa::pkcs8::EncodePrivateKey;
use rsa::rand_core::OsRng;
use serde_json::{Map, Value, json};

use crate::actions::oauth::ACCESS_TOKEN_MINUTES;
use crate::models::{SigningKey, User};

#[derive(Debug, thiserror::Error)]
#[error("the signing key can't be used")]
pub struct KeyError;

pub const SCOPES: [&str; 3] = ["openid", "profile", "email"];

/// The session entry holding when the person last proved who they are.
pub const AUTH_TIME: &str = "auth_time";

pub fn issuer() -> String {
    laravel::config().app.url.clone()
}

pub fn discovery() -> Value {
    let issuer = issuer();
    let at = |path: &str| format!("{issuer}{path}");

    json!({
        "issuer": issuer,
        "authorization_endpoint": at("/oauth/authorize"),
        "token_endpoint": at("/api/oauth/token"),
        "userinfo_endpoint": at("/api/oauth/userinfo"),
        "revocation_endpoint": at("/api/oauth/revoke"),
        "end_session_endpoint": at("/oauth/logout"),
        "jwks_uri": at("/.well-known/jwks.json"),
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "scopes_supported": SCOPES,
        "claims_supported": ["iss", "sub", "aud", "exp", "iat", "auth_time", "nonce", "name", "email", "email_verified"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post", "none"],
        "code_challenge_methods_supported": ["S256"],
        "prompt_values_supported": ["none", "login"],
        "authorization_response_iss_parameter_supported": true,
        "request_parameter_supported": false,
        "request_uri_parameter_supported": false,
        "backchannel_logout_supported": true,
        "backchannel_logout_session_supported": false,
    })
}

/// What an application may know about the user. One that asks for no scope at all predates scopes
/// here and keeps receiving everything.
pub fn claims_about(user: &User, scope: Option<&str>) -> Map<String, Value> {
    let allows = |name: &str| scope.is_none_or(|scope| scope.split_whitespace().any(|granted| granted == name));
    let mut claims = Map::new();
    claims.insert("sub".to_owned(), json!(user.public_id));

    if allows("profile") {
        claims.insert("name".to_owned(), json!(user.name));
    }
    if allows("email") {
        claims.insert("email".to_owned(), json!(user.email));
        claims.insert("email_verified".to_owned(), json!(user.email_verified_at.is_some()));
    }

    claims
}

pub fn is_openid(scope: Option<&str>) -> bool {
    scope.is_some_and(|scope| scope.split_whitespace().any(|granted| granted == "openid"))
}

pub async fn id_token(
    user: &User,
    audience: &str,
    scope: Option<&str>,
    auth_time: Option<i64>,
    nonce: Option<&str>,
) -> laravel::Result<String> {
    let now = laravel::now().timestamp().as_second();
    let mut claims = claims_about(user, scope);
    claims.insert("iss".to_owned(), json!(issuer()));
    claims.insert("aud".to_owned(), json!(audience));
    claims.insert("iat".to_owned(), json!(now));
    claims.insert("exp".to_owned(), json!(now + ACCESS_TOKEN_MINUTES * 60));

    if let Some(auth_time) = auth_time {
        claims.insert("auth_time".to_owned(), json!(auth_time));
    }
    if let Some(nonce) = nonce {
        claims.insert("nonce".to_owned(), json!(nonce));
    }

    sign("JWT", &Value::Object(claims)).await
}

/// A compact RS256 JWT of the claims, with `kind` as its `typ`.
pub async fn sign(kind: &str, claims: &Value) -> laravel::Result<String> {
    let key = current_key().await?;
    let pair = key_pair(&key)?;
    let header = json!({ "alg": "RS256", "typ": kind, "kid": key.kid });
    let message = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header.to_string()),
        URL_SAFE_NO_PAD.encode(claims.to_string())
    );

    let mut signature = vec![0; pair.public().modulus_len()];
    pair.sign(
        &RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        message.as_bytes(),
        &mut signature,
    )
    .map_err(|_| KeyError)?;

    Ok(format!("{message}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

/// The claims of a token ESAS itself signed, however old it is.
pub async fn read_own(token: &str) -> laravel::Result<Option<Value>> {
    let mut parts = token.split('.');
    let (Some(header), Some(claims), Some(signature), None) = (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Ok(None);
    };
    let decode = |part: &str| URL_SAFE_NO_PAD.decode(part).ok();
    let parsed = |part: &str| decode(part).and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());

    let Some(kid) = parsed(header).and_then(|header| header["kid"].as_str().map(str::to_owned)) else {
        return Ok(None);
    };
    let Some(key) = SigningKey::first_where(SigningKey::kid.eq(&kid)).await? else {
        return Ok(None);
    };
    let public = public_parts(&key)?;
    let message = format!("{header}.{claims}");
    let is_ours = decode(signature).is_some_and(|signature| {
        public
            .verify(&RSA_PKCS1_2048_8192_SHA256, message.as_bytes(), &signature)
            .is_ok()
    });

    Ok(is_ours.then(|| parsed(claims)).flatten())
}

/// The public halves, which applications check signatures with.
pub async fn jwks() -> laravel::Result<Value> {
    current_key().await?;
    let keys = SigningKey::query().order_by(SigningKey::id.desc()).get().await?;

    let keys = keys
        .iter()
        .map(|key| {
            let public = public_parts(key)?;

            Ok(json!({
                "kty": "RSA",
                "use": "sig",
                "alg": "RS256",
                "kid": key.kid,
                "n": URL_SAFE_NO_PAD.encode(&public.n),
                "e": URL_SAFE_NO_PAD.encode(&public.e),
            }))
        })
        .collect::<laravel::Result<Vec<Value>>>()?;

    Ok(json!({ "keys": keys }))
}

/// Signs with a new key from now on. `revoke_old` is for a leaked key: nothing it signed is
/// accepted any more.
pub async fn rotate_key(revoke_old: bool) -> laravel::Result<SigningKey> {
    let key = generate_key().await?;
    if revoke_old {
        SigningKey::query().filter(SigningKey::id.lt(key.id)).delete().await?;
    }

    Ok(key)
}

/// Drops replaced keys once every token they signed has expired, with a day to spare.
pub async fn prune_keys() -> laravel::Result<()> {
    let Some(newest) = newest_key().await? else {
        return Ok(());
    };
    if newest.created_at < (laravel::now() - 24_i64.hours()).timestamp() {
        SigningKey::query()
            .filter(SigningKey::id.lt(newest.id))
            .delete()
            .await?;
    }

    Ok(())
}

async fn current_key() -> laravel::Result<SigningKey> {
    match newest_key().await? {
        Some(key) => Ok(key),
        None => generate_key().await,
    }
}

async fn newest_key() -> laravel::Result<Option<SigningKey>> {
    let keys = SigningKey::query()
        .order_by(SigningKey::id.desc())
        .limit(1)
        .get()
        .await?;

    Ok(keys.into_iter().next())
}

async fn generate_key() -> laravel::Result<SigningKey> {
    let private_key = task::spawn_blocking(|| -> laravel::Result<String> {
        let key = RsaPrivateKey::new(&mut OsRng, 2048)?;

        Ok(STANDARD.encode(key.to_pkcs8_der()?.as_bytes()))
    })
    .await??;

    create!(SigningKey {
        kid: str::random(24),
        private_key: private_key,
    })
    .await
}

fn key_pair(key: &SigningKey) -> laravel::Result<RsaKeyPair> {
    Ok(RsaKeyPair::from_pkcs8(&STANDARD.decode(&*key.private_key)?).map_err(|_| KeyError)?)
}

fn public_parts(key: &SigningKey) -> laravel::Result<RsaPublicKeyComponents<Vec<u8>>> {
    Ok(RsaPublicKeyComponents::from(key_pair(key)?.public()))
}
