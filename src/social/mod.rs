//! Signing in with an account people already have. Google and Facebook speak plain OAuth, so the
//! framework runs them; the others need their own steps, in `flows`.

mod flows;

use laravel::auth::social::{self, Driver, Email, Profile, Provider, Tokens};
use laravel::http::client;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Network {
    Google,
    Apple,
    Facebook,
    Instagram,
    Tiktok,
}

impl Network {
    pub const ALL: [Self; 5] = [Self::Google, Self::Apple, Self::Facebook, Self::Instagram, Self::Tiktok];

    pub fn key(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Apple => "apple",
            Self::Facebook => "facebook",
            Self::Instagram => "instagram",
            Self::Tiktok => "tiktok",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Apple => "Apple",
            Self::Facebook => "Facebook",
            Self::Instagram => "Instagram",
            Self::Tiktok => "TikTok",
        }
    }

    /// Whether this installation has the credentials to offer it.
    pub fn is_ready(self) -> bool {
        match self {
            Self::Apple => flows::AppleKey::configured().is_some(),
            _ => laravel::config().social.client(self.key()).is_some(),
        }
    }
}

/// Who a provider says just signed in.
#[derive(Debug, Serialize, Deserialize)]
pub struct Identity {
    pub network: Network,
    pub id: String,
    pub name: Option<String>,
    pub email: Option<String>,
    /// Only a verified address may be matched to an existing account.
    #[serde(default)]
    pub email_verified: bool,
}

/// What a provider sent back to the callback.
#[laravel::query]
pub struct Callback {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    /// Apple sends the person's name only here, and only the first time.
    pub name: Option<String>,
}

/// What a developer has to do before a provider's button works.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    label: &'static str,
    variables: Vec<String>,
    callback_url: String,
    console_url: &'static str,
    note: Option<&'static str>,
}

impl Network {
    pub fn setup(self) -> Setup {
        let prefix = self.key().to_uppercase();
        let suffixes: &[&str] = match self {
            Self::Apple => &["CLIENT_ID", "TEAM_ID", "KEY_ID", "PRIVATE_KEY_PATH"],
            _ => &["CLIENT_ID", "CLIENT_SECRET"],
        };
        let (console_url, note) = match self {
            Self::Google => ("https://console.cloud.google.com/apis/credentials", None),
            Self::Apple => (
                "https://developer.apple.com/account/resources/identifiers/list",
                Some("Perlu akun Apple Developer berbayar dan domain HTTPS. localhost tidak bisa dipakai."),
            ),
            Self::Facebook => (
                "https://developers.facebook.com/apps",
                Some("localhost hanya berlaku selama aplikasi berstatus development."),
            ),
            Self::Instagram => (
                "https://developers.facebook.com/apps",
                Some("Perlu HTTPS, dan hanya akun Instagram Business atau Creator yang bisa masuk."),
            ),
            Self::Tiktok => (
                "https://developers.tiktok.com/apps",
                Some("Perlu HTTPS. Isi Client key sebagai TIKTOK_CLIENT_ID."),
            ),
        };

        Setup {
            label: self.label(),
            variables: suffixes.iter().map(|suffix| format!("{prefix}_{suffix}")).collect(),
            callback_url: flows::callback_url(self),
            console_url,
            note,
        }
    }
}

#[derive(Serialize)]
pub struct Choice {
    pub key: Network,
    pub label: &'static str,
    pub ready: bool,
}

/// Production offers only what works; elsewhere the rest lead to their setup instructions.
pub fn choices() -> Vec<Choice> {
    let production = laravel::config().app.env.is_production();

    Network::ALL
        .into_iter()
        .map(|network| Choice {
            key: network,
            label: network.label(),
            ready: network.is_ready(),
        })
        .filter(|choice| choice.ready || !production)
        .collect()
}

pub fn redirect(network: Network, session: &Session) -> laravel::Result<Redirect> {
    match network {
        Network::Google => social::provider(Provider::GOOGLE)
            .with([("prompt", "select_account")])
            .redirect(),
        Network::Facebook => social::redirect(network.key()),
        _ => flows::redirect(network, session),
    }
}

pub async fn identity(network: Network, session: &Session, callback: &Callback) -> Result<Identity, social::Error> {
    if !matches!(network, Network::Google | Network::Facebook) {
        return flows::identity(network, session, callback).await;
    }

    let user = social::user(network.key()).await?;

    Ok(Identity {
        network,
        id: user.id,
        name: user.name,
        email_verified: user.email.as_ref().is_some_and(|email| email.verified),
        email: user.email.map(|email| email.address.to_lowercase()),
    })
}

pub struct Facebook;

impl Driver for Facebook {
    fn authorize_url(&self) -> String {
        "https://www.facebook.com/dialog/oauth".to_owned()
    }

    fn token_url(&self) -> String {
        "https://graph.facebook.com/oauth/access_token".to_owned()
    }

    fn scopes(&self) -> &[&str] {
        &["public_profile", "email"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        let profile: Value = client::get("https://graph.facebook.com/me?fields=id,name,email")
            .token(tokens.access_token())
            .ensure_successful()
            .await
            .and_then(|response| response.json())
            .map_err(|error| social::Error::Provider(format!("couldn't read the Facebook profile: {error}")))?;

        Ok(Profile {
            id: profile["id"].as_str().unwrap_or_default().to_owned(),
            name: profile["name"].as_str().map(str::to_owned),
            // Facebook doesn't say whether the address was confirmed, so we confirm it ourselves.
            email: profile["email"].as_str().map(|address| Email {
                address: address.to_owned(),
                verified: false,
            }),
            raw: profile,
            ..Profile::default()
        })
    }
}
