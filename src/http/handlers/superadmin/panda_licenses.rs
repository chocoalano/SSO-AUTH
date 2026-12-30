use laravel::db::col;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use laravel::validation::invalid;
use serde_json::json;

use crate::actions::billing::PERIODS;
use crate::actions::panda_licenses::{self, CHANGED_MEANWHILE, Details, described};
use crate::actions::{panda_orders, panda_refunds};
use crate::http::handlers::panda::{self, domain_from, license_row, order_row, revealing};
use crate::http::handlers::superadmin::{event_rows, shell};
use crate::http::middleware::can_encrypt_history;
use crate::models::{AuditEvent, Edition, PandaLicense, PandaOrder, PandaRefund, RefundStatus, User};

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
    /// What the form was opened with, so that a stale one can't undo what the buyer did since.
    seen_edition: Option<Edition>,
    seen_domain: Option<String>,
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
        let domain = domain_from(self.domain.as_deref())?;

        Ok(Details {
            edition,
            name: self.holder_name.clone(),
            email: self.holder_email.clone(),
            domain,
        })
    }
}

/// The license's page, showing the key this once.
pub fn reveal(license: &PandaLicense, key: &str, status: &str) -> laravel::Result<Redirect> {
    panda::reveal(format!("/superadmin/panda-licenses/{}", license.id), key, status)
}

/// The refund being asked for on a license, or a `404`, and how the audit trail names it.
pub async fn open_refund(license: &PandaLicense) -> laravel::Result<(PandaRefund, String)> {
    let refund = panda_refunds::open_for(license.id).await?.or_abort(404)?;

    Ok((refund, described(license)))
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

    // To be revoked before anything is sold for real.
    let trials = PandaOrder::query()
        .filter(
            PandaOrder::panda_license_id.is_in(page.items().iter().map(|license| Some(license.id)))
                & PandaOrder::paid_at.is_not_null()
                & PandaOrder::sandbox.eq(true),
        )
        .get()
        .await?;
    let trials: Vec<_> = trials.iter().filter_map(|order| order.panda_license_id).collect();

    let counts = json!({
        "all": PandaLicense::query().count().await?,
        "active": PandaLicense::query().filter(active()).count().await?,
        "ending": PandaLicense::query().filter(ending()).count().await?,
        "expired": PandaLicense::query().filter(expired()).count().await?,
        "revoked": PandaLicense::query().filter(PandaLicense::revoked_at.is_not_null()).count().await?,
    });

    let awaiting = PandaOrder::query()
        .filter(panda_orders::awaits_review())
        .order_by(PandaOrder::id.asc())
        .get()
        .await?;
    let mut reviews = Vec::new();
    for order in &awaiting {
        let mut row = order_row(order);
        if order.panda_license_id.is_none() {
            let licenses = panda_orders::licenses_for(order).await?;
            row["candidates"] = licenses.iter().map(license_row).collect();
        }
        reviews.push(row);
    }
    let refunds = PandaRefund::query()
        .filter(panda_refunds::is_open())
        .order_by(PandaRefund::id.asc())
        .get()
        .await?;

    Ok(inertia::render(
        "superadmin/PandaLicenses",
        props! {
            admin => shell(&admin, &session),
            licenses => page.map(|license| license_row(&license)),
            trials => trials,
            counts => counts,
            reviews => reviews,
            refunds => refunds,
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
        .filter(col("action").like("%panda_%") & col("target").like(format!("% · #{}", panda_license.id)))
        .order_by(AuditEvent::id.desc())
        .limit(10)
        .get()
        .await?;
    let owner = match panda_license.user_id {
        Some(user_id) => User::find(user_id).await?,
        None => None,
    };
    let orders = PandaOrder::query()
        .filter(PandaOrder::panda_license_id.eq(Some(panda_license.id)))
        .order_by(PandaOrder::id.desc())
        .get()
        .await?;
    let refund = panda_refunds::open_for(panda_license.id).await?;
    // Only once the buyer can't change it any more.
    let destination = refund
        .as_ref()
        .filter(|refund| refund.status == RefundStatus::Processing)
        .and_then(panda_refunds::destination);

    let page = inertia::render(
        "superadmin/PandaLicense",
        props! {
            admin => shell(&admin, &session),
            license => license_row(&panda_license),
            owner => owner.map(|owner| json!({ "id": owner.id, "name": owner.name, "email": owner.email })),
            orders => orders.iter().map(order_row).collect::<Vec<_>>(),
            refund => refund,
            destination => destination,
            history => event_rows(&history).await?,
            periods => PERIODS,
        },
    )
    .encrypt_history(can_encrypt_history());

    revealing(page, &session)
}

pub async fn update(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<LicenseForm>,
) -> laravel::Result<Redirect> {
    let details = form.details()?;
    if let Some(seen) = form.seen_edition {
        let seen_domain = form.seen_domain.as_deref().filter(|domain| !domain.is_empty());
        if seen != panda_license.edition || seen_domain != panda_license.domain.as_deref() {
            invalid!(edition => CHANGED_MEANWHILE);
        }
    }

    let license = panda_licenses::change(panda_license, details).await?;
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
