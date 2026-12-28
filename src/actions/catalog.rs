//! Changing what the platform offers. Done by its operator only.

use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::validation::invalid;
use spatie_permission::{Registrar, TeamRole};

use crate::actions::billing;
use crate::models::{BusinessApp, Group, TenantApplication};
use crate::support::catalog::{self, Catalog};

/// Names a tenant database already uses, which an application's schema or role would collide with.
const RESERVED: [&str; 5] = ["CORE", "OWNER", "PLATFORM", "PUBLIC", "BACKUP"];

pub struct Details {
    pub area: String,
    pub summary: String,
    pub group: Group,
    pub requires: Vec<String>,
}

/// Offers a new application, with the access roles tenants hand out for it.
pub async fn add(code: &str, details: Details) -> laravel::Result<BusinessApp> {
    let code = code.to_uppercase();
    let is_well_formed = (2..=10).contains(&code.len())
        && code.starts_with(|first: char| first.is_ascii_uppercase())
        && code
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit());

    if !is_well_formed {
        invalid!(app_code => "Kode berisi 2 sampai 10 huruf atau angka, diawali huruf.");
    }
    if RESERVED.contains(&code.as_str()) || code.starts_with("PG") {
        invalid!(app_code => "Kode ini dipakai oleh database. Pilih yang lain.");
    }

    db::transaction(async |_| {
        let apps = Catalog::load().await?;
        if apps.find(&code).is_some() {
            invalid!(app_code => "Kode ini sudah dipakai aplikasi lain.");
        }
        let requires = checked(&apps, &code, &details.requires)?;
        let position = apps.all().iter().map(|app| app.position).max().unwrap_or_default() + 1;
        let app = create!(BusinessApp {
            code: code.clone(),
            area: details.area.clone(),
            summary: details.summary.clone(),
            category: details.group,
            requires: Json(requires),
            position: position,
        })
        .await?;
        create_roles(&code).await?;

        Ok(app)
    })
    .await
}

pub async fn change(mut app: BusinessApp, details: Details) -> laravel::Result<BusinessApp> {
    db::transaction(async |_| {
        let apps = Catalog::load().await?;
        let requires = checked(&apps, &app.code, &details.requires)?;
        let mut needed = app.requires.to_vec();
        needed.sort();
        let mut wanted = requires.clone();
        wanted.sort();

        // A tenant's prerequisites were settled when it activated the application.
        if needed != wanted && is_in_use(&app.code).await? {
            invalid!(requires => "Prasyarat tidak bisa diubah selama masih ada tenant yang memakai aplikasi ini.");
        }
        // ... and a billing page only shows invoices of an application that stands alone.
        if needed != wanted && !wanted.is_empty() && billing::has_billing_page(&app.code).await? {
            invalid!(requires => "Aplikasi dengan halaman tagihan tidak bisa punya prasyarat.");
        }
        update!(app {
            area: details.area.clone(),
            summary: details.summary.clone(),
            category: details.group,
            requires: Json(requires),
        })
        .await?;

        Ok(())
    })
    .await?;

    Ok(app)
}

/// Stops offering the application. Tenants that have it keep it.
pub async fn retire(mut app: BusinessApp) -> laravel::Result<()> {
    let dependents: Vec<String> = Catalog::load()
        .await?
        .offered()
        .filter(|other| other.requires.contains(&app.code))
        .map(|other| other.code.clone())
        .collect();

    if !dependents.is_empty() {
        invalid!(application => format!(
            "{} masih menjadi prasyarat {}.",
            app.code,
            dependents.join(", ")
        ));
    }
    update!(app {
        retired_at: laravel::now()
    })
    .await?;

    Ok(())
}

pub async fn restore(mut app: BusinessApp) -> laravel::Result<()> {
    update!(app { retired_at: None }).await?;

    Ok(())
}

async fn is_in_use(code: &str) -> laravel::Result<bool> {
    TenantApplication::query()
        .filter(TenantApplication::app_code.eq(code) & TenantApplication::disabled_at.is_null())
        .exists()
        .await
}

/// The prerequisites as codes that are offered and lead back nowhere.
fn checked(apps: &Catalog, code: &str, requires: &[String]) -> laravel::Result<Vec<String>> {
    let mut known = Vec::new();

    for requirement in requires {
        let requirement = requirement.to_uppercase();
        if requirement == code {
            invalid!(requires => "Aplikasi tidak bisa menjadi prasyaratnya sendiri.");
        }
        if !apps.offered().any(|app| app.code == requirement) {
            invalid!(requires => format!("{requirement} tidak ada di katalog."));
        }
        if !known.contains(&requirement) {
            known.push(requirement);
        }
    }

    let mut graph = catalog::requirements(apps.all());
    graph.insert(code.to_owned(), known.clone());
    if catalog::order(&graph, code).is_err() {
        invalid!(requires => "Prasyarat ini membentuk lingkaran.");
    }

    Ok(known)
}

/// `<code>.user` opens the application; `<code>.admin` also manages who does.
async fn create_roles(code: &str) -> laravel::Result<()> {
    let registrar = laravel::resolve::<Registrar<TeamRole>>().await?;
    let code = code.to_lowercase();
    let access = format!("{code}.access");
    let manage = format!("{code}.manage");
    registrar.find_or_create_permission(&access, "web").await?;
    registrar.find_or_create_permission(&manage, "web").await?;

    let user = registrar
        .find_or_create_role(&format!("{code}.user"), "web", None)
        .await?;
    let admin = registrar
        .find_or_create_role(&format!("{code}.admin"), "web", None)
        .await?;
    registrar.role(&user).await?.give_permission_to(access.as_str()).await?;
    registrar
        .role(&admin)
        .await?
        .give_permissions_to([access.as_str(), manage.as_str()])
        .await?;

    Ok(())
}
