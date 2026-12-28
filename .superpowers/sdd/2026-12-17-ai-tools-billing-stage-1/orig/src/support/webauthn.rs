//! The checks of Web Authentication that a server makes. Attestation is not asked for, so nothing
//! here cares which make of device holds a key, only that the key answers.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::signature::{ECDSA_P256_SHA256_ASN1, RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents, UnparsedPublicKey};
use rsa::RsaPublicKey;
use rsa::pkcs8::DecodePublicKey;
use rsa::traits::PublicKeyParts;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use url::Url;

pub const ES256: i64 = -7;
pub const RS256: i64 = -257;

const USER_PRESENT: u8 = 0x01;
const USER_VERIFIED: u8 = 0x04;
const HAS_CREDENTIAL: u8 = 0x40;

/// The site keys are bound to. A key made for one origin never answers another, which is what
/// makes a passkey useless to a look-alike page.
pub struct RelyingParty {
    pub id: String,
    pub origin: String,
}

impl RelyingParty {
    pub fn of(url: &str) -> Option<Self> {
        let url = Url::parse(url).ok()?;

        Some(Self {
            id: url.host_str()?.to_owned(),
            origin: url.origin().ascii_serialization(),
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientData {
    r#type: String,
    challenge: String,
    origin: String,
    #[serde(default)]
    cross_origin: bool,
}

/// What the browser says it was asked to do, and where.
pub fn is_client_data_for(json: &[u8], kind: &str, challenge: &str, relying_party: &RelyingParty) -> bool {
    serde_json::from_slice::<ClientData>(json).is_ok_and(|data| {
        data.r#type == kind && data.challenge == challenge && data.origin == relying_party.origin && !data.cross_origin
    })
}

pub struct AuthenticatorData {
    pub sign_count: u32,
    /// Only present when a key is being made.
    pub credential_id: Option<Vec<u8>>,
}

/// Reads what the authenticator reports, refusing it unless it was for this site and the person
/// both touched it and proved who they are to it.
pub fn authenticator_data(bytes: &[u8], relying_party: &RelyingParty) -> Option<AuthenticatorData> {
    let site = bytes.get(..32)?;
    let flags = *bytes.get(32)?;
    let sign_count = u32::from_be_bytes(bytes.get(33..37)?.try_into().ok()?);
    let required = USER_PRESENT | USER_VERIFIED;
    if site != Sha256::digest(relying_party.id.as_bytes()).as_slice() || flags & required != required {
        return None;
    }

    let credential_id = if flags & HAS_CREDENTIAL == 0 {
        None
    } else {
        let length = usize::from(u16::from_be_bytes(bytes.get(53..55)?.try_into().ok()?));
        Some(bytes.get(55..55 + length)?.to_vec())
    };

    Some(AuthenticatorData {
        sign_count,
        credential_id,
    })
}

pub fn is_supported_key(algorithm: i64, public_key: &[u8]) -> bool {
    match algorithm {
        ES256 => elliptic_point(public_key).is_some(),
        RS256 => RsaPublicKey::from_public_key_der(public_key).is_ok_and(|key| key.size() >= 256),
        _ => false,
    }
}

/// Whether the key signed this answer: the authenticator data followed by the hash of the client
/// data.
pub fn is_signed_by(
    algorithm: i64,
    public_key: &[u8],
    authenticator_data: &[u8],
    client_data: &[u8],
    signature: &[u8],
) -> bool {
    let mut message = authenticator_data.to_vec();
    message.extend_from_slice(&Sha256::digest(client_data));

    match algorithm {
        ES256 => elliptic_point(public_key).is_some_and(|point| {
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, point)
                .verify(&message, signature)
                .is_ok()
        }),
        RS256 => RsaPublicKey::from_public_key_der(public_key).is_ok_and(|key| {
            RsaPublicKeyComponents {
                n: key.n().to_bytes_be(),
                e: key.e().to_bytes_be(),
            }
            .verify(&RSA_PKCS1_2048_8192_SHA256, &message, signature)
            .is_ok()
        }),
        _ => false,
    }
}

pub fn decode(value: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(value).ok()
}

/// A P-256 SubjectPublicKeyInfo is a fixed header followed by the uncompressed point.
fn elliptic_point(public_key: &[u8]) -> Option<&[u8]> {
    const HEADER: [u8; 26] = [
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
        0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    let point = public_key.strip_prefix(&HEADER)?;

    (point.len() == 65 && point[0] == 4).then_some(point)
}
