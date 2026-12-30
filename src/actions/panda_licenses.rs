//! Licenses for the Panda Panel package: who holds one, for which domain and until when, and the
//! signed answer their application gets when it asks.

use ::url::{Host, Url};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Dates, Span, Timestamp, ToSpan};
use laravel::validation::invalid;
use laravel::{db, mail, str, url};
use serde_json::{Value, json};

use crate::actions::billing::PERIODS;
use crate::actions::oauth::fingerprint;
use crate::actions::{oidc, panda_orders, panda_refunds, panda_signing};
use crate::mail::PandaNotice;
use crate::models::{AuditEvent, Edition, PandaLeftDomain, PandaLicense, Standing, User, is_under};

/// How long an application keeps running on its last permit when it can't reach us.
const PERMIT_DAYS: i64 = 14;
const REFUSAL_HOURS: i64 = 24;
const PERMIT_REFRESH_HOURS: i64 = 24;
const REFUSAL_REFRESH_MINUTES: i64 = 5;

/// How long a key stays with a domain it was used on.
pub const DOMAIN_DAYS: i64 = 14;
/// How long before it can go back to one it left. A permit lasts as long as `DOMAIN_DAYS`, so with less
/// two sites could take turns and both stay open on one key.
pub const RETURN_DAYS: i64 = 28;
/// The days before a license ends on which its holder is reminded.
const REMINDERS: [i64; 3] = [1, 7, 14];

/// Names that never leave a developer's machine or network.
const LOCAL_ENDINGS: [&str; 5] = ["test", "example", "invalid", "localhost", "local"];

pub const CHANGED_MEANWHILE: &str = "Varian atau domain lisensi ini berubah sejak formulirnya dibuka. Muat ulang \
                                     halaman, lalu ulangi perubahannya.";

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
        domain_changed_at: details.domain.as_ref().map(|_| now),
        domain: details.domain,
        starts_at: now,
        ends_at: now.plus(months.months()),
    })
    .await?;

    Ok((license, key))
}

/// The operator's change to a license they last saw as `seen`. A new address means a new holder, whose
/// account it becomes once they open it, and who shouldn't find somebody else's bills or refund there.
pub async fn change(seen: PandaLicense, details: Details) -> laravel::Result<PandaLicense> {
    let (license, unpaid) = db::transaction(async |_| {
        let mut license = held(seen.id).await?;
        if license.edition != seen.edition || license.domain != seen.domain {
            invalid!(edition => CHANGED_MEANWHILE);
        }

        let mut unpaid = Vec::new();
        if license.holder_email.to_lowercase() != details.email.to_lowercase() {
            if panda_refunds::open_for(license.id).await?.is_some() {
                invalid!(holder_email => "Selesaikan dulu refund lisensi ini sebelum memindahkannya ke orang lain.");
            }
            unpaid = panda_orders::close_for(license.id).await?;
            update!(license { user_id: None }).await?;
        }
        place(&mut license, details.domain.clone()).await?;
        update!(license {
            edition: details.edition,
            holder_name: details.name.clone(),
            holder_email: details.email.clone(),
        })
        .await?;

        Ok((license, unpaid))
    })
    .await?;
    panda_orders::call_off(&unpaid).await;

    Ok(license)
}

/// Puts the license on another domain, keeping note of the one its key was in use on.
async fn place(license: &mut PandaLicense, domain: Option<String>) -> laravel::Result<()> {
    if license.domain == domain {
        return Ok(());
    }

    let now = laravel::now().timestamp();
    if license.is_in_use()
        && let Some(left) = license.domain.clone()
    {
        create!(PandaLeftDomain {
            panda_license_id: license.id,
            domain: left,
            left_at: now,
        })
        .await?;
    }
    update!(license {
        domain: domain,
        domain_changed_at: Some(now),
    })
    .await?;

    forget_solved_mismatch(license).await
}

/// Drops the warning about a domain that the license covers by now.
async fn forget_solved_mismatch(license: &mut PandaLicense) -> laravel::Result<()> {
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

    Ok(())
}

/// Adds months after what is left, or from today if that has run out.
pub async fn extend(license: PandaLicense, months: i64) -> laravel::Result<PandaLicense> {
    ensure_offered(months)?;

    add_time(license, months.months()).await
}

/// Adds days, to make up for time in which a paid license didn't work.
pub async fn compensate(license: PandaLicense, days: i64) -> laravel::Result<PandaLicense> {
    if !(1..=90).contains(&days) {
        invalid!(days => "Isi 1 sampai 90 hari.");
    }

    add_time(license, days.days()).await
}

async fn add_time(license: PandaLicense, time: Span) -> laravel::Result<PandaLicense> {
    db::transaction(async |_| {
        let mut license = held(license.id).await?;
        let from = license.ends_at.max(laravel::now().timestamp());
        update!(license {
            ends_at: from.plus(time),
            reminded_days: None,
        })
        .await?;

        Ok(license)
    })
    .await
}

/// The license as it is now, held until the transaction ends.
pub async fn held(id: u64) -> laravel::Result<PandaLicense> {
    PandaLicense::query()
        .filter(PandaLicense::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)
}

/// Makes the licenses held under this person's verified address theirs, which is how those the
/// operator issued reach their holder's account.
pub async fn claim(user: &User) -> laravel::Result<()> {
    if user.email_verified_at.is_none() {
        return Ok(());
    }
    let email = &user.email;
    let unclaimed = PandaLicense::query()
        .filter(PandaLicense::user_id.is_null() & db::raw!("lower(holder_email) = lower({email})"))
        .get()
        .await?;

    for mut license in unclaimed {
        update!(license { user_id: Some(user.id) }).await?;
        AuditEvent::record_own(Some(user.id), "panda_license_claimed", described(&license)).await?;
    }

    Ok(())
}

pub async fn owned_by(user: &User) -> laravel::Result<Vec<PandaLicense>> {
    PandaLicense::query()
        .filter(PandaLicense::user_id.eq(Some(user.id)))
        .order_by(PandaLicense::id.desc())
        .get()
        .await
}

/// A license of theirs that already lets the key run on this domain.
pub async fn running_for(user_id: u64, domain: &str) -> laravel::Result<Option<PandaLicense>> {
    Ok(PandaLicense::query()
        .filter(
            PandaLicense::user_id.eq(Some(user_id))
                & PandaLicense::revoked_at.is_null()
                & PandaLicense::ends_at.gt(laravel::now().timestamp()),
        )
        .get()
        .await?
        .into_iter()
        .find(|license| license.covers(domain)))
}

/// From when the holder can move the license to another domain themselves. `None` is right away: it
/// has no domain, or the key was never used on the one it has.
pub fn movable_from(license: &PandaLicense) -> Option<Timestamp> {
    let from = license.on_domain_since().plus(DOMAIN_DAYS.days());

    (license.is_in_use() && from > laravel::now().timestamp()).then_some(from)
}

/// The holder's own change of domain.
pub async fn move_to(license: &PandaLicense, domain: String) -> laravel::Result<PandaLicense> {
    db::transaction(async |_| {
        let mut license = held(license.id).await?;
        if license.revoked_at.is_some() {
            invalid!(domain => "Lisensi ini sudah dicabut.");
        }
        if license.domain.as_ref() == Some(&domain) {
            return Ok(license);
        }
        if let Some(from) = movable_from(&license) {
            invalid!(domain => format!("Domain bisa diganti lagi mulai {}.", day(from)?));
        }

        if let Some(from) = open_again_from(&license, &domain).await? {
            invalid!(domain => format!("Kembali ke domain sebelumnya baru bisa mulai {}.", day(from)?));
        }
        place(&mut license, Some(domain.clone())).await?;

        Ok(license)
    })
    .await
}

/// From when the license can go to `domain`, for one that its key left too recently, or that is part
/// of such a one or the other way around. The place it was last in use is always open: leaving it for
/// a domain where the key was never used gains nothing, so that can be undone.
async fn open_again_from(license: &PandaLicense, domain: &str) -> laravel::Result<Option<Timestamp>> {
    let since = laravel::now().minus(RETURN_DAYS.days()).timestamp();
    let left = PandaLeftDomain::query()
        .filter(PandaLeftDomain::panda_license_id.eq(license.id) & PandaLeftDomain::left_at.gt(since))
        .order_by(PandaLeftDomain::left_at.desc())
        .order_by(PandaLeftDomain::id.desc())
        .get()
        .await?;
    let home = if license.is_in_use() {
        license.domain.as_ref()
    } else {
        left.first().map(|left| &left.domain)
    };

    Ok(left
        .iter()
        .filter(|left| Some(&left.domain) != home)
        .find(|left| is_under(&left.domain, domain) || is_under(domain, &left.domain))
        .map(|left| left.left_at.plus(RETURN_DAYS.days())))
}

/// Reminds holders whose license is about to end, once for each of `REMINDERS`. Whatever was missed
/// while the scheduler was down is not made up for. Returns how many it wrote to.
pub async fn remind() -> laravel::Result<usize> {
    let now = laravel::now().timestamp();
    let ending = PandaLicense::query()
        .filter(
            PandaLicense::revoked_at.is_null()
                & PandaLicense::ends_at.gt(now)
                & PandaLicense::ends_at.le(now.plus(REMINDERS[2].days())),
        )
        .get()
        .await?;
    let mut reminded = 0;

    for mut license in ending {
        let Some(due) = REMINDERS
            .into_iter()
            .find(|days| license.ends_at <= now.plus(days.days()))
        else {
            continue;
        };
        if license.reminded_days.is_some_and(|sent| sent <= due) {
            continue;
        }

        let holder = match license.user_id {
            Some(user_id) => User::find(user_id).await?,
            None => None,
        };
        mail::to(holder.map_or_else(|| license.holder_email.clone(), |holder| holder.email))
            .queue(PandaNotice {
                app_name: laravel::config().app.name.clone(),
                headline: format!("Lisensi Panda Panel berakhir {}", day(license.ends_at)?),
                name: license.holder_name.clone(),
                detail: format!(
                    "Lisensi untuk {} berakhir pada {}. Tidak ada masa tenggang: setelah itu panelnya di production \
                     terkunci sampai lisensinya diperpanjang. Key dan .env tidak perlu diganti.",
                    license.domain.as_deref().unwrap_or("aplikasi Anda"),
                    day(license.ends_at)?
                ),
                action: "Perpanjang lisensi".to_owned(),
                url: url::to(&format!("/panda-panel/licenses/{}", license.id)),
            })
            .await?;
        update!(license {
            reminded_days: Some(due)
        })
        .await?;
        reminded += 1;
    }

    Ok(reminded)
}

/// How a license is named in the audit trail, which keeps its number through a change of holder.
pub fn described(license: &PandaLicense) -> String {
    format!("{} · #{}", license.holder_name, license.id)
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
/// address, a name without a dot, one that only exists on a private network, or one that many
/// owners share, such as `co.id`.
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
        && psl::domain_str(host).is_some()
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

/// A date as people here write it.
fn day(moment: Timestamp) -> laravel::Result<String> {
    const MONTHS: [&str; 12] = [
        "Januari",
        "Februari",
        "Maret",
        "April",
        "Mei",
        "Juni",
        "Juli",
        "Agustus",
        "September",
        "Oktober",
        "November",
        "Desember",
    ];
    let date = moment.in_tz("Asia/Jakarta")?.date();

    Ok(format!(
        "{} {} {}",
        date.day(),
        MONTHS[date.month() as usize - 1],
        date.year()
    ))
}

pub fn ensure_offered(months: i64) -> laravel::Result<()> {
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
