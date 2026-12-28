use laravel::model::create;
use laravel::prelude::*;

use crate::actions::tenants;
use crate::http::handlers::companies::CompanyParam;
use crate::models::{AuditEvent, Branch, Company, Tenant, TenantPolicy, User};
use crate::tenancy;

#[laravel::input]
#[validate(authenticated)]
pub struct NewBranch {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "nama"
    )]
    name: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<CompanyParam>,
    Valid(new): Valid<NewBranch>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    tenants::ensure_ready(&tenant)?;

    let target = tenancy::on_core(&tenant, async || {
        let company = Company::find_or_fail(params.company).await?;
        create!(Branch {
            company_id: company.id,
            name: new.name.clone(),
        })
        .await?;

        Ok(format!("{} · {}", company.code, new.name))
    })
    .await?;
    AuditEvent::record_change(&user, &tenant, "branch_created", target).await?;

    Ok(Redirect::back().with("status", "Cabang ditambahkan."))
}
