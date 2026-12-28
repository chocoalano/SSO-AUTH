use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::actions::tenants;
use crate::http::handlers::tenants::shell;
use crate::models::{AuditEvent, Branch, Company, Tenant, TenantPolicy, TenantStatus, User};
use crate::tenancy;

/// Not bound as a model: companies are looked up in the tenant's own database.
#[derive(Deserialize)]
pub struct CompanyParam {
    pub company: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewCompany {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(12).message(":Attribute paling banyak :max karakter."),
        regex(r"\A[A-Za-z0-9-]+\z").message("Kode hanya boleh huruf, angka, dan tanda hubung."),
        label = "kode"
    )]
    code: String,
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "nama"
    )]
    name: String,
}

#[laravel::input(fills = Company)]
#[validate(authenticated)]
pub struct CompanyName {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "nama"
    )]
    name: String,
}

pub async fn index(Authenticated(user): Authenticated<User>, tenant: Tenant) -> laravel::Result<Page> {
    let companies = if tenant.status == TenantStatus::Active {
        tenancy::on_core(&tenant, with_branches).await?
    } else {
        Vec::new()
    };

    Ok(inertia::render(
        "console/Companies",
        props! {
            console => shell(&user, Some(&tenant)).await?,
            companies => companies,
        },
    ))
}

async fn with_branches() -> laravel::Result<Vec<Value>> {
    let companies = Company::query().order_by(Company::id.asc()).get().await?;
    let branches = Branch::query().order_by(Branch::id.asc()).get().await?;

    Ok(companies
        .iter()
        .map(|company| {
            let branches: Vec<Value> = branches
                .iter()
                .filter(|branch| branch.company_id == company.id)
                .map(|branch| json!({ "id": branch.id, "name": branch.name }))
                .collect();

            json!({
                "id": company.id,
                "code": company.code,
                "name": company.name,
                "archived": company.archived_at.is_some(),
                "createdAt": company.created_at,
                "branches": branches,
            })
        })
        .collect())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Valid(new): Valid<NewCompany>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;

    let company = tenants::add_company(&tenant, &new.code, &new.name).await?;
    AuditEvent::record_change(&user, &tenant, "company_created", &company.code).await?;

    Ok(Redirect::back().with("status", "Perusahaan ditambahkan."))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<CompanyParam>,
    Valid(change): Valid<CompanyName>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    tenants::ensure_ready(&tenant)?;

    let code = tenancy::on_core(&tenant, async || {
        let mut company = Company::find_or_fail(params.company).await?;
        update!(company { ..change }).await?;

        Ok(company.code)
    })
    .await?;
    AuditEvent::record_change(&user, &tenant, "company_renamed", code).await?;

    Ok(Redirect::back().with("status", "Nama perusahaan disimpan."))
}
