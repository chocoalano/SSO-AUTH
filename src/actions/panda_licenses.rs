//! Licenses for the Panda Panel package: who holds one, for which domain and until when, and the
//! signed answer their application gets when it asks.

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str;
use laravel::time::{Dates, Timestamp, ToSpan};
use laravel::validation::invalid;
use serde_json::{Value, json};
use url::{Host, Url};

use crate::actions::billing::PERIODS;
use crate::actions::oauth::fingerprint;
use crate::actions::{oidc, panda_signing};
use crate::models::{Edition, PandaLicense, Standing};

/// How long an application keeps running on its last permit when it can't reach us.
const PERMIT_DAYS: i64 = 14;
const REFUSAL_HOURS: i64 = 24;
const PERMIT_REFRESH_HOURS: i64 = 24;
const REFUSAL_REFRESH_MINUTES: i64 = 5;

/// Names that never leave a developer's machine or network.
const LOCAL_ENDINGS: [&str; 5] = ["test", "example", "invalid", "localhost", "local"];

pub struct Details {
    pub edition: Edition,
    pub name: String,
    pub email: String,
    pub domain: Option<String>,
}

/// Starts a license today, returning its key along with it.
pub async fn issue(details: Details, months: i64) -> laravel::Result<(PandaLicense, String)> {
    ensure_offered(months)?;
    let key = new_key();
    let now = laravel::now().timestamp();
    let license = create!(PandaLicense {
        key: key.clone(),
        key_hash: fingerprint(&key),
        key_hint: hint(&key),
        edition: details.edition,
        holder_name: details.name,
        holder_email: details.email,
        domain: details.domain,
        starts_at: now,
        ends_at: now.plus(months.months()),
    })
    .await?;

    Ok((license, key))
}

pub async fn change(mut license: PandaLicense, details: Details) -> laravel::Result<PandaLicense> {
    update!(license {
        edition: details.edition,
        holder_name: details.name,
        holder_email: details.email,
        domain: details.domain,
    })
    .await?;
    if license
        .mismatched_host
        .as_deref()
        .is_some_and(|host| license.covers(host))
    {
        update!(license {
            mismatched_at: None,
            mismatched_host: None,
        })
        .await?;
    }

    Ok(license)
}

/// Adds months after what is left, or from today if that has run out.
pub async fn extend(license: PandaLicense, months: i64) -> laravel::Result<PandaLicense> {
    ensure_offered(months)?;

    db::transaction(async |_| {
        let mut license = PandaLicense::query()
            .filter(PandaLicense::id.eq(license.id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        let from = license.ends_at.max(laravel::now().timestamp());
        update!(license {
            ends_at: from.plus(months.months())
        })
        .await?;

        Ok(license)
    })
    .await
}

/// Gives the license a new key. The old one is unknown from now on, and so what it was used for no
/// longer says anything about this license.
pub async fn replace_key(mut license: PandaLicense) -> laravel::Result<String> {
    let key = new_key();
    update!(license {
        key: key.clone(),
        key_hash: fingerprint(&key),
        key_hint: hint(&key),
        mismatched_at: None,
        mismatched_host: None,
    })
    .await?;

    Ok(key)
}

pub async fn revoke(mut license: PandaLicense) -> laravel::Result<()> {
    update!(license {
        revoked_at: laravel::now()
    })
    .await?;

    Ok(())
}

pub async fn restore(mut license: PandaLicense) -> laravel::Result<()> {
    update!(license { revoked_at: None }).await?;

    Ok(())
}

/// The bare name of a site, however it was typed or pasted. `None` for what can't be licensed: an
/// address, a name without a dot, or one that only exists on a private network.
pub fn domain_of(input: &str) -> Option<String> {
    let input = input.trim();
    let url = if input.contains("://") {
        Url::parse(input)
    } else {
        Url::parse(&format!("https://{input}"))
    }
    .ok()?;
    let Some(Host::Domain(host)) = url.host() else {
        return None;
    };
    let host = host.trim_end_matches('.');
    let host = host.strip_prefix("www.").unwrap_or(host);
    let is_name = |label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '-')
    };
    let (_, ending) = host.rsplit_once('.')?;
    let is_licensable = matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && host.len() <= 253
        && host.split('.').all(is_name)
        && !LOCAL_ENDINGS.contains(&ending);

    is_licensable.then(|| host.to_owned())
}

/// Whether `key` lets the site at `host` run the package, as a token only we can have signed. A
/// refusal is signed as well: the package takes nothing else as one, so that a broken server or a
/// proxy's error page never locks a paying customer out.
pub async fn check(key: &str, host: &str, version: Option<&str>) -> laravel::Result<String> {
    let now = laravel::now().timestamp();
    let asked = shortened(&host.trim().trim_end_matches('.').to_lowercase());
    let host = domain_of(&asked).unwrap_or_else(|| asked.clone());
    let license = PandaLicense::first_where(PandaLicense::key_hash.eq(fingerprint(key))).await?;

    let mut claims = json!({
        "iss": oidc::issuer(),
        "sub": fingerprint(key),
        "status": status_of(license.as_ref(), &host),
        "domain": asked,
        "iat": now.as_second(),
        "exp": now.plus(REFUSAL_HOURS.hours()).as_second(),
        "refresh_after": now.plus(REFUSAL_REFRESH_MINUTES.minutes()).as_second(),
        "ends_at": license.as_ref().map(|license| license.ends_at.as_second()),
    });
    if let Some(license) = license {
        if claims["status"] == "active" {
            permit(&mut claims, &license, now);
        }
        remember(license, host, version).await?;
    }

    panda_signing::sign(&claims).await
}

fn status_of(license: Option<&PandaLicense>, host: &str) -> &'static str {
    let Some(license) = license else {
        return "unknown";
    };

    match license.standing() {
        Standing::Revoked => "revoked",
        Standing::Expired => "expired",
        Standing::Active if license.domain.is_none() => "domain_missing",
        Standing::Active if !license.covers(host) => "domain_mismatch",
        Standing::Active => "active",
    }
}

fn permit(claims: &mut Value, license: &PandaLicense, now: Timestamp) {
    let expires = now.plus(PERMIT_DAYS.days()).min(license.ends_at);

    claims["edition"] = json!(license.edition);
    claims["domain"] = json!(license.domain);
    claims["exp"] = json!(expires.as_second());
    claims["refresh_after"] = json!(now.plus(PERMIT_REFRESH_HOURS.hours()).min(expires).as_second());
}

/// Notes where the key was used, apart for a domain it isn't for.
async fn remember(mut license: PandaLicense, host: String, version: Option<&str>) -> laravel::Result<()> {
    if license.domain.is_some() && !license.covers(&host) {
        update!(license {
            mismatched_at: laravel::now(),
            mismatched_host: Some(host),
        })
        .await?;
    } else {
        update!(license {
            last_checked_at: laravel::now(),
            last_checked_host: Some(host),
            last_checked_version: version.map(shortened),
        })
        .await?;
    }

    Ok(())
}

fn ensure_offered(months: i64) -> laravel::Result<()> {
    if !PERIODS.contains(&months) {
        invalid!(months => "Pilih 1, 3, 6, atau 12 bulan.");
    }

    Ok(())
}

fn new_key() -> String {
    format!("panda_{}", str::random(40))
}

fn hint(key: &str) -> String {
    key[key.len() - 4..].to_owned()
}

/// What a caller says about itself, cut to what its column holds.
fn shortened(value: &str) -> String {
    value.chars().take(255).collect()
}
