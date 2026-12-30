use laravel::crypt;
use laravel::db::col;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::billing::PERIODS;
use crate::actions::panda_licenses::{self, Details};
use crate::http::handlers::superadmin::{event_rows, shell};
use crate::models::{AuditEvent, Edition, PandaLicense, User};

/// The session entry carrying a license key to the one page that shows it, encrypted: sessions may
/// be kept in a table as they are.
const KEY: &str = "panda_license_key";

/// How close to its end a license is listed as ending.
const ENDING_DAYS: i64 = 14;

#[laravel::query]
pub struct Listing {
    q: Option<String>,
    status: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LicenseForm {
    edition: Option<Edition>,
    #[validate(
        required.message("Nama pemegang wajib diisi."),
        // Leaves room for the license's number next to it in the audit trail.
        max_length(200).message("Nama paling banyak :max karakter.")
    )]
    holder_name: String,
    #[validate(
        required.message("Email pemegang wajib diisi."),
        email.message("Masukkan alamat email yang valid."),
        max_length(255).message("Email paling banyak :max karakter.")
    )]
    holder_email: String,
    /// The production site. A license without one is refused everywhere until it has it.
    domain: Option<String>,
    /// Only read when issuing: later on a license is extended instead.
    months: Option<i64>,
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
}

impl LicenseForm {
    fn details(&self) -> laravel::Result<Details> {
        let Some(edition) = self.edition else {
            invalid!(edition => "Pilih varian lisensinya.");
        };
        let domain = match self.domain.as_deref().map(str::trim).filter(|typed| !typed.is_empty()) {
            Some(typed) => match panda_licenses::domain_of(typed) {
                Some(domain) => Some(domain),
                None => invalid!(domain => "Tulis nama domain production, misalnya tokomaju.id. Alamat IP dan \
                                            domain lokal tidak bisa dipakai."),
            },
            None => None,
        };

        Ok(Details {
            edition,
            name: self.holder_name.clone(),
            email: self.holder_email.clone(),
            domain,
        })
    }
}

/// How a license is named in the audit trail, which keeps its number through a change of holder.
pub fn described(license: &PandaLicense) -> String {
    format!("{} · #{}", license.holder_name, license.id)
}

/// The license's page, showing the key this once.
pub fn reveal(license: &PandaLicense, key: &str, status: &str) -> laravel::Result<Redirect> {
    Ok(Redirect::to(format!("/superadmin/panda-licenses/{}", license.id))
        .with("status", status)
        .with(KEY, crypt::encrypt_string(key)?))
}

fn summary(license: &PandaLicense) -> Value {
    json!({
        "id": license.id,
        "holderName": license.holder_name,
        "holderEmail": license.holder_email,
        "domain": license.domain,
        "keyHint": license.key_hint,
        "edition": license.edition,
        "standing": license.standing(),
        "startsAt": license.starts_at,
        "endsAt": license.ends_at,
        "revokedAt": license.revoked_at,
        "lastCheckedAt": license.last_checked_at,
        "lastCheckedHost": license.last_checked_host,
        "lastCheckedVersion": license.last_checked_version,
        "mismatchedAt": license.mismatched_at,
        "mismatchedHost": license.mismatched_host,
    })
}

pub async fn index(
    Authenticated(admin): Authenticated<User>,
    session: Session,
    Query(listing): Query<Listing>,
) -> laravel::Result<Page> {
    let now = laravel::now().timestamp();
    let soon = laravel::now().plus(ENDING_DAYS.days()).timestamp();
    let active = || PandaLicense::revoked_at.is_null() & PandaLicense::ends_at.gt(now);
    let ending = || active() & PandaLicense::ends_at.le(soon);
    let expired = || PandaLicense::revoked_at.is_null() & PandaLicense::ends_at.le(now);

    let term = listing.q.as_deref().filter(|term| !term.is_empty());
    let mut query = PandaLicense::query().filter(term.map(|term| {
        PandaLicense::holder_name.contains(term)
            | PandaLicense::holder_email.contains(term)
            | PandaLicense::domain.contains(term)
            | PandaLicense::key_hint.contains(term)
    }));
    query = match listing.status.as_deref() {
        Some("active") => query.filter(active()),
        Some("ending") => query.filter(ending()),
        Some("expired") => query.filter(expired()),
        Some("revoked") => query.filter(PandaLicense::revoked_at.is_not_null()),
        _ => query,
    };
    let page = query
        .order_by(PandaLicense::id.desc())
        .paginate(15)
        .await?
        .with_query_string();

    let counts = json!({
        "all": PandaLicense::query().count().await?,
        "active": PandaLicense::query().filter(active()).count().await?,
        "ending": PandaLicense::query().filter(ending()).count().await?,
        "expired": PandaLicense::query().filter(expired()).count().await?,
        "revoked": PandaLicense::query().filter(PandaLicense::revoked_at.is_not_null()).count().await?,
    });

    Ok(inertia::render(
        "superadmin/PandaLicenses",
        props! {
            admin => shell(&admin, &session),
            licenses => page.map(|license| summary(&license)),
            counts => counts,
            periods => PERIODS,
            filters => json!({ "q": listing.q, "status": listing.status }),
        },
    ))
}

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    Valid(form): Valid<LicenseForm>,
) -> laravel::Result<Redirect> {
    let (license, key) = panda_licenses::issue(form.details()?, form.months.unwrap_or_default()).await?;
    AuditEvent::record_admin(
        &admin,
        None,
        "admin_panda_license_issued",
        described(&license),
        &form.reason,
    )
    .await?;

    reveal(&license, &key, "Key dibuat.")
}

pub async fn show(
    Authenticated(admin): Authenticated<User>,
    session: Session,
    panda_license: PandaLicense,
) -> laravel::Result<Page> {
    let history = AuditEvent::query()
        .filter(col("action").like("admin_panda_license_%") & col("target").like(format!("% · #{}", panda_license.id)))
        .order_by(AuditEvent::id.desc())
        .limit(10)
        .get()
        .await?;
    let page = inertia::render(
        "superadmin/PandaLicense",
        props! {
            admin => shell(&admin, &session),
            license => summary(&panda_license),
            history => event_rows(&history).await?,
            periods => PERIODS,
        },
    );

    // Not a prop: the browser keeps those in its history, where Back would show the key again.
    Ok(match session.get::<String>(KEY) {
        Some(encrypted) => page.flash("licenseKey", crypt::decrypt_string(&encrypted)?),
        None => page,
    })
}

pub async fn update(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<LicenseForm>,
) -> laravel::Result<Redirect> {
    let license = panda_licenses::change(panda_license, form.details()?).await?;
    AuditEvent::record_admin(
        &admin,
        None,
        "admin_panda_license_changed",
        described(&license),
        &form.reason,
    )
    .await?;

    Ok(Redirect::back().with("status", "Perubahan disimpan."))
}
