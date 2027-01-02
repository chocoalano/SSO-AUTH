//! The password every tenant's runtime roles share, and how PostgreSQL is told about it.
//!
//! One password for all tenants is a product decision. What keeps tenants apart is that each role
//! may only connect to its own database; someone who knows the password and another tenant's role
//! name can sign in as that role. Roles get their password only from here, so giving each tenant its
//! own later changes this file and nothing that calls it.

use std::num::NonZeroU32;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::rand::{SecureRandom, SystemRandom};
use ring::{digest, hmac, pbkdf2};
use url::Url;

use crate::tenancy::{self, TenancyError, settings};

const ITERATIONS: NonZeroU32 = NonZeroU32::new(4096).unwrap();

/// The password runtime roles sign in with. Letters, digits, `-` and `_` only, so that it reads the
/// same in a connection URL as in PostgreSQL.
pub fn runtime_password() -> Result<String, TenancyError> {
    let password = settings().shared_password;

    if is_usable(&password) {
        Ok(password)
    } else {
        Err(TenancyError::WeakSharedPassword)
    }
}

/// What `ALTER ROLE ... PASSWORD` takes in place of the password itself, so that the password never
/// appears in a statement the server or the application might log (RFC 5803).
pub fn scram_verifier(password: &str) -> laravel::Result<String> {
    let mut salt = [0_u8; 16];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| laravel::Error::msg("the system has no randomness to salt a password with"))?;

    let mut salted = [0_u8; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        ITERATIONS,
        &salt,
        password.as_bytes(),
        &mut salted,
    );
    let key = hmac::Key::new(hmac::HMAC_SHA256, &salted);
    let stored = digest::digest(&digest::SHA256, hmac::sign(&key, b"Client Key").as_ref());
    let server = hmac::sign(&key, b"Server Key");

    Ok(format!(
        "SCRAM-SHA-256${ITERATIONS}:{}${}:{}",
        STANDARD.encode(salt),
        STANDARD.encode(stored.as_ref()),
        STANDARD.encode(server.as_ref())
    ))
}

/// The password the support login of one mode signs in with, from its URL. A process that has no
/// such setting can't open the login, and doesn't close one that is open.
pub fn support_password(mode: &str) -> Result<Option<String>, TenancyError> {
    let settings = settings();
    let Some(url) = settings.login_url(mode) else {
        return Ok(None);
    };

    support_password_in(url, &tenancy::support_login(mode)?).map(Some)
}

/// The password in a support login URL, if the URL is the login's and the password is one a URL
/// and PostgreSQL read the same.
pub fn support_password_in(url: &str, login: &str) -> Result<String, TenancyError> {
    let url = Url::parse(url).map_err(|_| TenancyError::WrongSupportLogin)?;
    let password = url.password().unwrap_or_default();

    if url.username() == login && is_usable(password) {
        Ok(password.to_owned())
    } else {
        Err(TenancyError::WrongSupportLogin)
    }
}

fn is_usable(password: &str) -> bool {
    password.len() >= 24
        && password
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
