//! Time-based one-time passwords (RFC 6238) as authenticator apps expect them: SHA-1, six digits.

use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use url::form_urlencoded;

pub const PERIOD: i64 = 30;

const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn generate_secret() -> String {
    let mut bytes = [0; 20];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("the system has a random source");

    encode(&bytes)
}

pub fn code_at(secret: &str, step: i64) -> Option<String> {
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &decode(secret)?);
    let digest = hmac::sign(&key, &step.to_be_bytes());
    let digest = digest.as_ref();
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    let word = u32::from_be_bytes(digest[offset..offset + 4].try_into().ok()?) & 0x7fff_ffff;

    Some(format!("{:06}", word % 1_000_000))
}

/// The step the code belongs to, allowing for a clock that is one step off.
pub fn matching_step(secret: &str, code: &str, unix_seconds: i64) -> Option<i64> {
    let now = unix_seconds / PERIOD;

    (now - 1..=now + 1).find(|step| code_at(secret, *step).as_deref() == Some(code))
}

/// What the QR code carries.
pub fn uri(secret: &str, email: &str, issuer: &str) -> String {
    let (issuer, account) = (encoded(issuer), encoded(email));

    format!("otpauth://totp/{issuer}:{account}?secret={secret}&issuer={issuer}")
}

// Authenticator apps show a `+` as it is, so a space has to be `%20`...
fn encoded(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

fn encode(bytes: &[u8]) -> String {
    let (mut text, mut buffer, mut bits) = (String::new(), 0_u32, 0);

    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(char::from(ALPHABET[(buffer >> bits) as usize & 31]));
        }
    }
    if bits > 0 {
        text.push(char::from(ALPHABET[(buffer << (5 - bits)) as usize & 31]));
    }

    text
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let (mut bytes, mut buffer, mut bits) = (Vec::new(), 0_u32, 0);

    for character in text.bytes() {
        let value = ALPHABET.iter().position(|letter| *letter == character)?;
        buffer = (buffer << 5) | value as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }

    Some(bytes)
}
