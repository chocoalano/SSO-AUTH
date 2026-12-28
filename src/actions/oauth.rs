use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use laravel::db::{self, values};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str;
use laravel::validation::invalid;
use sha2::{Digest, Sha256};
use url::Url;

use crate::actions::{applications, billing, tenants, two_factor};
use crate::jobs::Notice;
use crate::models::{AuditEvent, OauthClient, OauthCode, OauthToken, User};
use crate::support::catalog::Catalog;

pub const ACCESS_TOKEN_MINUTES: i64 = 15;

/// What was settled at sign-in, carried from the code to every token renewed from it.
#[derive(Default, Clone)]
pub struct Granted {
    pub scope: Option<String>,
    pub auth_time: Option<i64>,
}

pub struct TokenPair {
    pub access_token: String,
    pub refresh_token: String,
}

#[derive(Debug, thiserror::Error)]
#[error(
    "`{0}` can't be used as a redirect URI: use HTTPS (HTTP is only for localhost) without a fragment. A client \
     without a secret may also use its own scheme, such as com.example.app://callback"
)]
pub struct InvalidRedirectUri(String);

#[derive(Debug, thiserror::Error)]
#[error("`{0}` isn't an application in the catalog")]
pub struct UnknownApplication(String);

/// Registers an application, returning its secret once when it's confidential.
pub async fn register_client(
    name: &str,
    redirect_uris: &[String],
    post_logout_redirect_uri: Option<&str>,
    confidential: bool,
) -> laravel::Result<(OauthClient, Option<String>)> {
    for uri in redirect_uris.iter().map(String::as_str).chain(post_logout_redirect_uri) {
        if !may_return_to(uri, confidential) {
            return Err(InvalidRedirectUri(uri.to_owned()).into());
        }
    }

    let secret = confidential.then(|| str::random(48));
    let client = create!(OauthClient {
        client_id: str::random(32),
        name: name,
        secret_hash: secret.as_deref().map(fingerprint),
        redirect_uris: redirect_uris.join("\n"),
        post_logout_redirect_uri: post_logout_redirect_uri.map(str::to_owned),
        billing_page: false,
    })
    .await?;

    AuditEvent::record(None, "client_registered", None).await?;

    Ok((client, secret))
}

#[derive(Debug, thiserror::Error)]
#[error("a public client has no secret")]
pub struct NoSecret;

/// Gives a confidential client a new secret. The old one works for another day, unless it leaked:
/// then it stops now, and so does every token the application holds.
pub async fn rotate_secret(mut client: OauthClient, revoke_old: bool) -> laravel::Result<String> {
    let Some(old) = client.secret_hash.clone() else {
        return Err(NoSecret.into());
    };
    let secret = str::random(48);

    update!(client {
        secret_hash: Some(fingerprint(&secret)),
        previous_secret_hash: (!revoke_old).then_some(old),
        previous_secret_expires_at: (!revoke_old).then(|| laravel::now().plus(24_i64.hours())),
        secret_rotated_at: laravel::now(),
    })
    .await?;

    if revoke_old {
        revoke_everyone(client.id).await?;
    }

    AuditEvent::record(None, "client_secret_rotated", None).await?;

    Ok(secret)
}

/// Every code and token the application holds, for all its users.
pub async fn revoke_everyone(oauth_client_id: u64) -> laravel::Result<()> {
    let mut holders: Vec<u64> = OauthToken::query()
        .filter(OauthToken::oauth_client_id.eq(oauth_client_id) & OauthToken::revoked_at.is_null())
        .pluck(OauthToken::user_id)
        .await?;
    holders.sort_unstable();
    holders.dedup();

    for user_id in holders {
        revoke_for_client(user_id, oauth_client_id).await?;
    }
    update!(OauthCode::query().filter(OauthCode::oauth_client_id.eq(oauth_client_id) & OauthCode::used_at.is_null()) {
        used_at: laravel::now(),
    })
    .await?;

    Ok(())
}

/// Where the application wants to hear about its users. Both are replaced.
pub async fn set_notification_uris(
    mut client: OauthClient,
    backchannel_logout_uri: Option<&str>,
    events_uri: Option<&str>,
) -> laravel::Result<OauthClient> {
    for uri in backchannel_logout_uri.into_iter().chain(events_uri) {
        if !is_safe_redirect_uri(uri) {
            return Err(InvalidRedirectUri(uri.to_owned()).into());
        }
    }

    update!(client {
        backchannel_logout_uri: backchannel_logout_uri.map(str::to_owned),
        events_uri: events_uri.map(str::to_owned),
    })
    .await?;

    Ok(client)
}

/// Restricts a client to tenants that activated the application, and lists it in their launcher.
pub async fn link_to_application(
    mut client: OauthClient,
    code: &str,
    launch_url: Option<&str>,
) -> laravel::Result<OauthClient> {
    let apps = Catalog::load().await?;
    let app = apps.find(code).ok_or_else(|| UnknownApplication(code.to_owned()))?;

    if let Some(url) = launch_url.filter(|url| !is_safe_redirect_uri(url)) {
        return Err(InvalidRedirectUri(url.to_owned()).into());
    }

    update!(client {
        app_code: Some(app.code.clone()),
        launch_url: launch_url.map(str::to_owned),
    })
    .await?;

    Ok(client)
}

/// Lets the application show the tenant's billing itself. Its owners then keep getting in to pay
/// after the subscription runs out, so only a client that can prove who it is may be marked.
pub async fn set_billing_page(mut client: OauthClient, on: bool) -> laravel::Result<OauthClient> {
    if on {
        may_show_billing(client.app_code.as_deref(), client.secret_hash.is_some()).await?;
    }
    update!(client { billing_page: on }).await?;

    Ok(client)
}

/// Fails unless a client like this may have a billing page: it asks the billing API with its
/// secret, about one application that stands alone and has a quota to meter out.
pub async fn may_show_billing(app_code: Option<&str>, confidential: bool) -> laravel::Result<()> {
    let Some(code) = app_code else {
        invalid!(billing_page => "Halaman tagihan hanya untuk klien yang terikat ke aplikasi katalog.");
    };
    if !confidential {
        invalid!(billing_page => "Aplikasi tanpa secret tidak bisa memakai API tagihan.");
    }
    // ... and no prerequisites, or its renewals would be invoices shared with them.
    if Catalog::load()
        .await?
        .find(code)
        .is_some_and(|app| !app.requires.is_empty())
    {
        invalid!(billing_page => "Halaman tagihan hanya untuk aplikasi tanpa prasyarat.");
    }
    if billing::lacks_quota(code).await? {
        invalid!(billing_page => "Isi kuota kredit bulanan pada harga aplikasinya dulu.");
    }

    Ok(())
}

/// Everything about a client that can be changed after it was registered.
pub struct Settings {
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub post_logout_redirect_uri: Option<String>,
    pub app_code: Option<String>,
    pub launch_url: Option<String>,
    pub backchannel_logout_uri: Option<String>,
    pub events_uri: Option<String>,
    pub billing_page: bool,
}

/// Saves addresses the caller has checked with `is_safe_redirect_uri`.
pub async fn update_client(mut client: OauthClient, settings: Settings) -> laravel::Result<OauthClient> {
    let was_open_to = client.app_code.clone();
    let showed_billing = client.billing_page;

    update!(client {
        name: settings.name,
        redirect_uris: settings.redirect_uris.join("\n"),
        post_logout_redirect_uri: settings.post_logout_redirect_uri,
        app_code: settings.app_code,
        launch_url: settings.launch_url,
        backchannel_logout_uri: settings.backchannel_logout_uri,
        events_uri: settings.events_uri,
        billing_page: settings.billing_page,
    })
    .await?;

    // Restricting the client may leave people holding tokens they could no longer get.
    // ... as may taking the billing page away, which let lapsed owners stay signed in.
    if client.app_code.is_some() && (client.app_code != was_open_to || (showed_billing && !client.billing_page)) {
        applications::close_lost_access().await?;
    }

    Ok(client)
}

/// Switches the application off: no more sign-ins, and what it holds stops working now.
pub async fn disable(mut client: OauthClient) -> laravel::Result<()> {
    update!(client {
        disabled_at: laravel::now()
    })
    .await?;

    revoke_everyone(client.id).await
}

pub async fn enable(mut client: OauthClient) -> laravel::Result<()> {
    update!(client { disabled_at: None }).await?;

    Ok(())
}

/// Whether the client is open to the user: unlinked clients are, linked ones need a tenant that grants them.
pub async fn is_open_to(client: &OauthClient, user_id: u64) -> laravel::Result<bool> {
    Ok(match &client.app_code {
        Some(_) => !tenants::granting_to(client, user_id).await?.is_empty(),
        None => true,
    })
}

/// Whether the user's account is in a state to act through an application at all.
pub async fn may_receive_tokens(client: &OauthClient, user_id: u64) -> laravel::Result<bool> {
    let Some(user) = User::find(user_id).await? else {
        return Ok(false);
    };
    if client.disabled_at.is_some()
        || user.is_suspended()
        || user.email_verified_at.is_none()
        || two_factor::is_owed_by(&user).await?
    {
        return Ok(false);
    }

    is_open_to(client, user_id).await
}

pub async fn issue_code(
    client: &OauthClient,
    user_id: u64,
    redirect_uri: &str,
    code_challenge: &str,
    nonce: Option<&str>,
    granted: &Granted,
) -> laravel::Result<String> {
    let code = str::random(48);

    create!(OauthCode {
        code_hash: fingerprint(&code),
        oauth_client_id: client.id,
        user_id: user_id,
        redirect_uri: redirect_uri,
        code_challenge: code_challenge,
        scope: granted.scope.clone(),
        nonce: nonce.map(str::to_owned),
        auth_time: granted.auth_time,
        expires_at: laravel::now().plus(60.seconds()),
    })
    .await?;

    Ok(code)
}

pub async fn issue_tokens(oauth_client_id: u64, user_id: u64) -> laravel::Result<TokenPair> {
    issue_granted_tokens(oauth_client_id, user_id, &Granted::default()).await
}

pub async fn issue_granted_tokens(oauth_client_id: u64, user_id: u64, granted: &Granted) -> laravel::Result<TokenPair> {
    let tokens = TokenPair {
        access_token: str::random(48),
        refresh_token: str::random(64),
    };

    create!(OauthToken {
        oauth_client_id: oauth_client_id,
        user_id: user_id,
        access_token_hash: fingerprint(&tokens.access_token),
        access_expires_at: laravel::now().plus(ACCESS_TOKEN_MINUTES.minutes()),
        refresh_token_hash: fingerprint(&tokens.refresh_token),
        refresh_expires_at: laravel::now().plus(30_i64.days()),
        scope: granted.scope.clone(),
        auth_time: granted.auth_time,
    })
    .await?;

    db::table("oauth_connections")
        .insert_or_ignore([values! {
            user_id: user_id,
            oauth_client_id: oauth_client_id,
            created_at: laravel::now(),
            updated_at: laravel::now(),
        }])
        .await?;

    Ok(tokens)
}

pub async fn revoke_all(user_id: u64) -> laravel::Result<()> {
    announce_logout(user_id, None).await?;

    update!(OauthToken::query().filter(OauthToken::user_id.eq(user_id) & OauthToken::revoked_at.is_null()) {
        revoked_at: laravel::now(),
    })
    .await?;

    update!(OauthCode::query().filter(OauthCode::user_id.eq(user_id) & OauthCode::used_at.is_null()) {
        used_at: laravel::now(),
    })
    .await?;

    Ok(())
}

pub async fn revoke_for_client(user_id: u64, oauth_client_id: u64) -> laravel::Result<()> {
    announce_logout(user_id, Some(oauth_client_id)).await?;

    update!(OauthToken::query().filter(
        OauthToken::user_id.eq(user_id)
            & OauthToken::oauth_client_id.eq(oauth_client_id)
            & OauthToken::revoked_at.is_null()
    ) {
        revoked_at: laravel::now(),
    })
    .await?;

    Ok(())
}

/// Tells the applications holding tokens that are about to be revoked, one or all of them.
async fn announce_logout(user_id: u64, only: Option<u64>) -> laravel::Result<()> {
    let tokens = OauthToken::query()
        .filter(
            OauthToken::user_id.eq(user_id)
                & OauthToken::revoked_at.is_null()
                & OauthToken::refresh_expires_at.gt(laravel::now()),
        )
        .get()
        .await?;
    let mut clients: Vec<u64> = tokens
        .iter()
        .map(|token| token.oauth_client_id)
        .filter(|id| only.is_none_or(|only| *id == only))
        .collect();
    clients.sort_unstable();
    clients.dedup();

    match User::find(user_id).await? {
        Some(user) => applications::tell(clients, &user.public_id.to_string(), Notice::LoggedOut).await,
        None => Ok(()),
    }
}

/// Rotated and revoked tokens stay until their refresh token expires, to recognise a replay.
pub async fn prune_expired() -> laravel::Result<()> {
    OauthCode::query()
        .filter(OauthCode::expires_at.lt(laravel::now()))
        .delete()
        .await?;
    OauthToken::query()
        .filter(OauthToken::refresh_expires_at.lt(laravel::now()))
        .delete()
        .await?;

    Ok(())
}

/// Accepts the secret from HTTP Basic or the request body.
pub async fn authenticate_client(
    authorization: Option<&str>,
    client_id: &Option<String>,
    client_secret: &Option<String>,
) -> laravel::Result<Option<OauthClient>> {
    let (client_id, secret) = match authorization.and_then(basic_credentials) {
        Some((client_id, secret)) => (Some(client_id), Some(secret)),
        None => (client_id.clone(), client_secret.clone()),
    };

    let Some(client_id) = client_id else {
        return Ok(None);
    };
    let query = OauthClient::client_id.eq(client_id) & OauthClient::disabled_at.is_null();
    let Some(client) = OauthClient::first_where(query).await? else {
        return Ok(None);
    };

    let secret_matches = match &client.secret_hash {
        Some(_) => secret.is_some_and(|secret| client.accepts_secret_hash(&fingerprint(&secret))),
        None => true,
    };

    Ok(secret_matches.then_some(client))
}

fn basic_credentials(header: &str) -> Option<(String, String)> {
    let decoded = STANDARD.decode(header.strip_prefix("Basic ")?).ok()?;
    let (client_id, secret) = std::str::from_utf8(&decoded).ok()?.split_once(':')?;

    Some((client_id.to_owned(), secret.to_owned()))
}

/// Who an access token still speaks for, through which application, with what scope.
pub async fn token_owner(access_token: Option<&str>) -> laravel::Result<Option<(User, OauthClient, Option<String>)>> {
    let Some(access_token) = access_token else {
        return Ok(None);
    };
    let query = OauthToken::access_token_hash.eq(fingerprint(access_token)) & OauthToken::revoked_at.is_null();
    let Some(token) = OauthToken::first_where(query).await? else {
        return Ok(None);
    };

    if !token.access_expires_at.is_future() {
        return Ok(None);
    }

    let Some(user) = User::find(token.user_id).await?.filter(|user| !user.is_suspended()) else {
        return Ok(None);
    };

    let client = OauthClient::find_or_fail(token.oauth_client_id).await?;

    Ok(client.disabled_at.is_none().then_some((user, client, token.scope)))
}

/// How codes, tokens and client secrets are stored, which is also the PKCE `S256` transformation.
pub fn fingerprint(value: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(value.as_bytes()))
}

/// HTTPS, or HTTP on this machine, and no fragment.
pub fn is_safe_redirect_uri(uri: &str) -> bool {
    let Ok(url) = Url::parse(uri) else {
        return false;
    };
    let is_local = matches!(url.host_str(), Some("localhost" | "127.0.0.1"));

    url.fragment().is_none() && (url.scheme() == "https" || (url.scheme() == "http" && is_local))
}

/// Where a client's users may be sent back to. An application without a secret, such as a phone's,
/// may also use a scheme of its own made of a domain name (RFC 8252 §7.1): PKCE is what keeps
/// another application claiming the same scheme from using the code.
pub fn may_return_to(uri: &str, confidential: bool) -> bool {
    is_safe_redirect_uri(uri)
        || !confidential && Url::parse(uri).is_ok_and(|url| url.fragment().is_none() && url.scheme().contains('.'))
}
