//! Apple, Instagram and TikTok don't fit the framework's token exchange: Apple signs its client
//! secret, Instagram wraps the token in a `data` list, and TikTok calls the client ID `client_key`.

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use laravel::auth::social::{Error, Provider};
use laravel::http::client;
use laravel::prelude::*;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use serde_json::{Value, json};
use url::Url;

use super::{Callback, Identity, Network};
use crate::config::services::Apple;

const APPLE: &str = "https://appleid.apple.com";

pub struct AppleKey {
    client_id: String,
    team_id: String,
    key_id: String,
    path: String,
}

impl AppleKey {
    pub fn configured() -> Option<Self> {
        let settings = laravel::config().section::<Apple>().clone();

        Some(Self {
            client_id: settings.client_id?,
            team_id: settings.team_id?,
            key_id: settings.key_id?,
            path: settings.private_key_path?,
        })
    }

    /// Apple takes a short-lived token signed with the `.p8` key instead of a fixed secret.
    async fn client_secret(&self) -> Result<String, Error> {
        let unusable = |reason: &str| Error::Provider(format!("Apple's private key {} {reason}", self.path));
        let pem = tokio::fs::read_to_string(&self.path)
            .await
            .map_err(|_| unusable("can't be read"))?;
        let der = STANDARD
            .decode(
                pem.lines()
                    .filter(|line| !line.starts_with("-----"))
                    .collect::<String>(),
            )
            .map_err(|_| unusable("isn't a PEM file"))?;
        let random = SystemRandom::new();
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &der, &random)
            .map_err(|_| unusable("isn't an ES256 key"))?;

        let issued = laravel::now().timestamp().as_second();
        let header = json!({ "alg": "ES256", "kid": self.key_id });
        let claims = json!({
            "iss": self.team_id,
            "iat": issued,
            "exp": issued + 300,
            "aud": APPLE,
            "sub": self.client_id,
        });
        let message = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let signature = key
            .sign(&random, message.as_bytes())
            .map_err(|_| unusable("couldn't sign"))?;

        Ok(format!("{message}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

pub fn redirect(network: Network, session: &Session) -> laravel::Result<Redirect> {
    laravel::abort_if(!network.is_ready(), 404)?;

    let state = laravel::str::random(40);
    session.put(&state_key(network), &state);
    let callback = callback_url(network);

    let (endpoint, client_id, mut parameters) = match network {
        Network::Apple => (
            "https://appleid.apple.com/auth/authorize",
            ("client_id", AppleKey::configured().map(|key| key.client_id)),
            vec![("scope", "name email"), ("response_mode", "form_post")],
        ),
        Network::Instagram => (
            "https://www.instagram.com/oauth/authorize",
            ("client_id", client_of(network).map(|(id, _)| id)),
            vec![("scope", "instagram_business_basic")],
        ),
        _ => (
            "https://www.tiktok.com/v2/auth/authorize/",
            ("client_key", client_of(network).map(|(id, _)| id)),
            vec![("scope", "user.info.basic")],
        ),
    };
    let id = client_id.1.unwrap_or_default();
    parameters.extend([
        (client_id.0, id.as_str()),
        ("redirect_uri", callback.as_str()),
        ("response_type", "code"),
        ("state", state.as_str()),
    ]);
    let url = Url::parse_with_params(endpoint, parameters).map_err(|error| Error::Provider(error.to_string()))?;

    Ok(Redirect::to(String::from(url)))
}

pub async fn identity(network: Network, session: &Session, callback: &Callback) -> Result<Identity, Error> {
    if !network.is_ready() {
        return Err(Error::NotConfigured(Provider::new(network.key())));
    }

    let expected: Option<String> = session.pull(&state_key(network));
    if callback.error.is_some() {
        return Err(Error::Denied);
    }
    if expected.is_none() || expected != callback.state {
        return Err(Error::InvalidState);
    }
    let code = callback.code.as_deref().ok_or(Error::InvalidState)?;

    let identity = match network {
        Network::Apple => apple(code, callback.name.clone()).await?,
        Network::Instagram => instagram(code).await?,
        _ => tiktok(code).await?,
    };
    if identity.id.is_empty() {
        return Err(Error::Provider(format!("{}'s profile has no ID", network.label())));
    }

    Ok(identity)
}

async fn apple(code: &str, name: Option<String>) -> Result<Identity, Error> {
    let key = AppleKey::configured().ok_or_else(|| Error::NotConfigured(Provider::new("apple")))?;
    let secret = key.client_secret().await?;
    let redirect = callback_url(Network::Apple);
    let body = exchange(
        "https://appleid.apple.com/auth/token",
        &[
            ("client_id", &key.client_id),
            ("client_secret", &secret),
            ("code", code),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &redirect),
        ],
    )
    .await?;

    // The token came straight from Apple over TLS, so OpenID Connect doesn't require checking its
    // signature; who issued it and for whom still matter.
    let claims: Value = body["id_token"]
        .as_str()
        .and_then(|token| token.split('.').nth(1))
        .and_then(|payload| URL_SAFE_NO_PAD.decode(payload).ok())
        .and_then(|payload| serde_json::from_slice(&payload).ok())
        .ok_or_else(|| Error::Provider("Apple sent no readable ID token".to_owned()))?;
    let current = claims["exp"].as_i64().unwrap_or_default() > laravel::now().timestamp().as_second();
    if claims["iss"] != APPLE || claims["aud"] != key.client_id.as_str() || !current {
        return Err(Error::Provider(
            "Apple's ID token isn't for this application".to_owned(),
        ));
    }

    Ok(Identity {
        network: Network::Apple,
        id: text(&claims["sub"]),
        name,
        email: claims["email"].as_str().map(str::to_lowercase),
        email_verified: claims["email_verified"] == true || claims["email_verified"] == "true",
    })
}

async fn instagram(code: &str) -> Result<Identity, Error> {
    let (id, secret) = client_of(Network::Instagram).unwrap_or_default();
    let redirect = callback_url(Network::Instagram);
    let body = exchange(
        "https://api.instagram.com/oauth/access_token",
        &[
            ("client_id", &id),
            ("client_secret", &secret),
            ("code", code),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &redirect),
        ],
    )
    .await?;
    let token = body["data"].get(0).unwrap_or(&body);

    let url = Url::parse_with_params(
        "https://graph.instagram.com/me",
        [
            ("fields", "user_id,username"),
            ("access_token", token["access_token"].as_str().unwrap_or_default()),
        ],
    )
    .map_err(|error| Error::Provider(error.to_string()))?;
    let profile: Value = client::get(String::from(url))
        .ensure_successful()
        .await
        .and_then(|response| response.json())
        .map_err(|_| Error::Provider("couldn't read the Instagram profile".to_owned()))?;

    Ok(Identity {
        network: Network::Instagram,
        id: text(&profile["user_id"]),
        name: profile["username"].as_str().map(str::to_owned),
        email: None,
        email_verified: false,
    })
}

async fn tiktok(code: &str) -> Result<Identity, Error> {
    let (key, secret) = client_of(Network::Tiktok).unwrap_or_default();
    let redirect = callback_url(Network::Tiktok);
    let token = exchange(
        "https://open.tiktokapis.com/v2/oauth/token/",
        &[
            ("client_key", &key),
            ("client_secret", &secret),
            ("code", code),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &redirect),
        ],
    )
    .await?;
    let profile: Value = client::get("https://open.tiktokapis.com/v2/user/info/?fields=open_id,display_name")
        .token(token["access_token"].as_str().unwrap_or_default())
        .ensure_successful()
        .await
        .and_then(|response| response.json())
        .map_err(|error| Error::Provider(format!("couldn't read the TikTok profile: {error}")))?;
    let user = &profile["data"]["user"];

    Ok(Identity {
        network: Network::Tiktok,
        id: text(&user["open_id"]),
        name: user["display_name"].as_str().map(str::to_owned),
        email: None,
        email_verified: false,
    })
}

async fn exchange(endpoint: &str, fields: &[(&str, &str)]) -> Result<Value, Error> {
    let response = client::post(endpoint)
        .accept_json()
        .form(fields)
        .await
        .map_err(|error| Error::Provider(format!("couldn't reach {endpoint}: {error}")))?;
    let body: Value = response.json().unwrap_or_default();

    if !response.successful() || body.get("error").is_some() {
        return Err(Error::Provider(format!(
            "{endpoint} refused the code with HTTP {}",
            response.status().as_u16()
        )));
    }

    Ok(body)
}

fn client_of(network: Network) -> Option<(String, String)> {
    laravel::config()
        .social
        .client(network.key())
        .map(|client| (client.client_id.clone(), client.client_secret.clone()))
}

/// Apple posts its answer, so its callback is the stateless route that turns it into a visit.
pub fn callback_url(network: Network) -> String {
    if network == Network::Apple {
        return laravel::url::to("/api/auth/apple/callback");
    }

    match laravel::config()
        .social
        .client(network.key())
        .and_then(|client| client.redirect.clone())
    {
        Some(redirect) => laravel::url::to(&redirect),
        None => laravel::url::to(&format!("/auth/{}/callback", network.key())),
    }
}

fn state_key(network: Network) -> String {
    format!("oauth_state.{}", network.key())
}

/// Providers send IDs as text or as numbers.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}
