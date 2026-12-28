use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::actions::{billing, catalog as offer};
use crate::http::handlers::superadmin::{shell, tally};
use crate::models::{AppPrice, AuditEvent, BusinessApp, Group, OauthClient, TenantApplication, User};
use crate::support::catalog::Catalog;

#[laravel::input]
#[validate(authenticated)]
pub struct ApplicationForm {
    /// Fixed once added: it names a schema in every tenant database that uses the application. Not
    /// `code`, which carries the authenticator code of the same request.
    app_code: Option<String>,
    #[validate(
        required.message("Nama bidang wajib diisi."),
        max_length(100).message("Nama bidang paling banyak :max karakter.")
    )]
    area: String,
    #[validate(
        required.message("Keterangan wajib diisi."),
        max_length(500).message("Keterangan paling banyak :max karakter.")
    )]
    summary: String,
    group: Group,
    requires: Option<Vec<String>>,
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
}

#[derive(Deserialize)]
pub struct AppParam {
    pub app: String,
}

impl ApplicationForm {
    fn details(&self) -> offer::Details {
        offer::Details {
            area: self.area.clone(),
            summary: self.summary.clone(),
            group: self.group,
            requires: self.requires.clone().unwrap_or_default(),
        }
    }
}

pub async fn index(Authenticated(admin): Authenticated<User>, session: Session) -> laravel::Result<Page> {
    let catalog = Catalog::load().await?;
    let prices = AppPrice::query().get().await?;
    let using: Vec<String> = TenantApplication::query()
        .filter(TenantApplication::disabled_at.is_null())
        .pluck(TenantApplication::app_code)
        .await?;
    let clients: Vec<Option<String>> = OauthClient::query().pluck(OauthClient::app_code).await?;
    let (using, clients) = (tally(using), tally(clients.into_iter().flatten()));

    let applications: Vec<Value> = catalog
        .all()
        .iter()
        .map(|app| {
            let dependents: Vec<&str> = catalog
                .offered()
                .filter(|other| other.requires.contains(&app.code))
                .map(|other| other.code.as_str())
                .collect();
            let price = prices.iter().find(|price| price.app_code == app.code);

            json!({
                "code": app.code,
                "area": app.area,
                "summary": app.summary,
                "group": app.category,
                "requires": app.requires,
                "dependents": dependents,
                "retired": app.is_retired(),
                "price": price.map(|price| price.monthly_amount),
                "credits": price.and_then(|price| price.monthly_credits),
                "tenants": using.get(&app.code).copied().unwrap_or_default(),
                "clients": clients.get(&app.code).copied().unwrap_or_default(),
            })
        })
        .collect();

    Ok(inertia::render(
        "superadmin/Applications",
        props! {
            admin => shell(&admin, &session),
            applications => applications,
            paymentsEnabled => billing::enforced(),
        },
    ))
}

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    Valid(form): Valid<ApplicationForm>,
) -> laravel::Result<Redirect> {
    let app = offer::add(form.app_code.as_deref().unwrap_or_default(), form.details()).await?;
    AuditEvent::record_admin(&admin, None, "admin_application_added", &app.code, &form.reason).await?;

    Ok(Redirect::back().with("status", format!("{} ditambahkan ke katalog.", app.code)))
}

pub async fn update(
    Authenticated(admin): Authenticated<User>,
    Params(params): Params<AppParam>,
    Valid(form): Valid<ApplicationForm>,
) -> laravel::Result<Redirect> {
    let app = offer::change(find(&params.app).await?, form.details()).await?;
    AuditEvent::record_admin(&admin, None, "admin_application_changed", &app.code, &form.reason).await?;

    Ok(Redirect::back().with("status", format!("{} diperbarui.", app.code)))
}

pub async fn find(code: &str) -> laravel::Result<BusinessApp> {
    Catalog::load().await?.find(code).cloned().or_abort(404)
}
