//! Signing in with a key kept on the person's own device.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str;
use serde_json::{Value, json};

use crate::actions::accounts;
use crate::models::{AuditEvent, Passkey, User};
use crate::support::webauthn::{self, RelyingParty};

const ADDING: &str = "passkey_adding";
const SIGNING_IN: &str = "passkey_signing_in";

/// What the browser needs to make a key. Only given out after the password was confirmed, and
/// holding it is what allows storing the key.
pub async fn offer_to_add(user: &User, session: &Session) -> laravel::Result<Value> {
    let existing = Passkey::query().filter(Passkey::user_id.eq(user.id)).get().await?;
    let known: Vec<Value> = existing
        .iter()
        .map(|passkey| json!({ "type": "public-key", "id": passkey.credential_id }))
        .collect();

    Ok(json!({
        "challenge": new_challenge(session, ADDING),
        "rp": { "id": relying_party()?.id, "name": laravel::config().app.name },
        "user": {
            "id": URL_SAFE_NO_PAD.encode(user.public_id.to_string()),
            "name": user.email,
            "displayName": user.name,
        },
        "pubKeyCredParams": [
            { "type": "public-key", "alg": webauthn::ES256 },
            { "type": "public-key", "alg": webauthn::RS256 },
        ],
        "authenticatorSelection": { "residentKey": "required", "userVerification": "required" },
        "excludeCredentials": known,
        "attestation": "none",
        "timeout": 60_000,
    }))
}

/// The browser's answer when it made a key.
pub struct NewKey<'a> {
    pub name: &'a str,
    pub client_data_json: &'a str,
    pub authenticator_data: &'a str,
    pub public_key: &'a str,
    pub algorithm: i64,
}

pub async fn add(user: &User, session: &Session, key: NewKey<'_>, ip: String) -> laravel::Result<bool> {
    let Some(challenge) = session.pull::<String>(ADDING) else {
        return Ok(false);
    };
    let relying_party = relying_party()?;
    let (Some(client_data), Some(data), Some(public_key)) = (
        webauthn::decode(key.client_data_json),
        webauthn::decode(key.authenticator_data),
        webauthn::decode(key.public_key),
    ) else {
        return Ok(false);
    };
    let credential_id = webauthn::authenticator_data(&data, &relying_party).and_then(|data| data.credential_id);
    let is_genuine = webauthn::is_client_data_for(&client_data, "webauthn.create", &challenge, &relying_party)
        && webauthn::is_supported_key(key.algorithm, &public_key);
    let Some(credential_id) = credential_id.filter(|_| is_genuine) else {
        return Ok(false);
    };

    let credential_id = URL_SAFE_NO_PAD.encode(credential_id);
    if Passkey::first_where(Passkey::credential_id.eq(&credential_id))
        .await?
        .is_some()
    {
        return Ok(false);
    }
    create!(Passkey {
        user_id: user.id,
        name: key.name,
        credential_id: credential_id,
        public_key: URL_SAFE_NO_PAD.encode(public_key),
        algorithm: key.algorithm,
        sign_count: 0,
    })
    .await?;

    AuditEvent::record(user.id, "passkey_added", Some(ip)).await?;
    accounts::notify(
        user,
        "Passkey ditambahkan",
        &format!(
            "Perangkat \"{}\" sekarang bisa masuk ke akun Anda tanpa password.",
            key.name
        ),
    )
    .await?;

    Ok(true)
}

pub async fn remove(user: &User, passkey: Passkey, ip: String) -> laravel::Result<()> {
    let name = passkey.name.clone();
    passkey.delete().await?;

    AuditEvent::record(user.id, "passkey_removed", Some(ip)).await?;
    accounts::notify(
        user,
        "Passkey dihapus",
        &format!("Perangkat \"{name}\" tidak bisa lagi dipakai untuk masuk."),
    )
    .await
}

/// What the browser needs to ask a device for a signature. Any key for this site may answer, so
/// nobody has to type an email first.
pub fn offer_to_sign_in(session: &Session) -> laravel::Result<Value> {
    Ok(json!({
        "challenge": new_challenge(session, SIGNING_IN),
        "rpId": relying_party()?.id,
        "userVerification": "required",
        "timeout": 60_000,
    }))
}

/// The browser's answer when it signed in.
pub struct Assertion<'a> {
    pub credential_id: &'a str,
    pub client_data_json: &'a str,
    pub authenticator_data: &'a str,
    pub signature: &'a str,
}

/// Whose key signed the challenge this session was given. A challenge answers once.
pub async fn authenticate(session: &Session, answer: Assertion<'_>) -> laravel::Result<Option<User>> {
    let Some(challenge) = session.pull::<String>(SIGNING_IN) else {
        return Ok(None);
    };
    let Some(passkey) = Passkey::first_where(Passkey::credential_id.eq(answer.credential_id)).await? else {
        return Ok(None);
    };
    let relying_party = relying_party()?;
    let (Some(client_data), Some(data), Some(signature), Some(public_key)) = (
        webauthn::decode(answer.client_data_json),
        webauthn::decode(answer.authenticator_data),
        webauthn::decode(answer.signature),
        webauthn::decode(&passkey.public_key),
    ) else {
        return Ok(None);
    };
    let Some(reported) = webauthn::authenticator_data(&data, &relying_party) else {
        return Ok(None);
    };
    let is_genuine = webauthn::is_client_data_for(&client_data, "webauthn.get", &challenge, &relying_party)
        && webauthn::is_signed_by(passkey.algorithm, &public_key, &data, &client_data, &signature);
    let sign_count = i64::from(reported.sign_count);
    // Most passkeys always say zero; one that counts must keep counting up.
    let is_copy = (sign_count > 0 || passkey.sign_count > 0) && sign_count <= passkey.sign_count;
    if !is_genuine || is_copy {
        return Ok(None);
    }

    update!(Passkey::query().filter(Passkey::id.eq(passkey.id)) {
        sign_count: sign_count,
        last_used_at: laravel::now(),
    })
    .await?;

    Ok(User::find(passkey.user_id).await?.filter(|user| !user.is_suspended()))
}

fn new_challenge(session: &Session, key: &str) -> String {
    let challenge = str::random(48);
    let challenge = URL_SAFE_NO_PAD.encode(challenge);
    session.put(key, &challenge);

    challenge
}

fn relying_party() -> laravel::Result<RelyingParty> {
    RelyingParty::of(&laravel::config().app.url).or_abort(500)
}
