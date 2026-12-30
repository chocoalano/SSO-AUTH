//! RSA keys, and the compact RS256 tokens signed with them.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use laravel::task;
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair, RsaPublicKeyComponents};
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use rsa::rand_core::OsRng;
use rsa::{RsaPrivateKey, RsaPublicKey};
use serde_json::{Value, json};

#[derive(Debug, thiserror::Error)]
#[error("the signing key can't be used")]
pub struct KeyError;

/// A new private key, as PKCS#8 DER in Base64.
pub async fn generate_key() -> laravel::Result<String> {
    task::spawn_blocking(|| -> laravel::Result<String> {
        let key = RsaPrivateKey::new(&mut OsRng, 2048)?;

        Ok(STANDARD.encode(key.to_pkcs8_der()?.as_bytes()))
    })
    .await?
}

/// A compact RS256 JWT of the claims, with `kind` as its `typ`.
pub fn sign(private_key: &str, kid: &str, kind: &str, claims: &Value) -> laravel::Result<String> {
    let pair = key_pair(private_key)?;
    let header = json!({ "alg": "RS256", "typ": kind, "kid": kid });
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

pub fn public_parts(private_key: &str) -> laravel::Result<RsaPublicKeyComponents<Vec<u8>>> {
    Ok(RsaPublicKeyComponents::from(key_pair(private_key)?.public()))
}

/// The public half as other software is given it.
pub fn public_pem(private_key: &str) -> laravel::Result<String> {
    let key = RsaPrivateKey::from_pkcs8_der(&STANDARD.decode(private_key)?)?;

    Ok(RsaPublicKey::from(&key).to_public_key_pem(LineEnding::LF)?)
}

fn key_pair(private_key: &str) -> laravel::Result<RsaKeyPair> {
    Ok(RsaKeyPair::from_pkcs8(&STANDARD.decode(private_key)?).map_err(|_| KeyError)?)
}
