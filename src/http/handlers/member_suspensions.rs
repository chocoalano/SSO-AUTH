use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::tenants;
use crate::http::handlers::members::authorize_change;
use crate::models::{AuditEvent, Membership, Tenant, User};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    membership: Membership,
) -> laravel::Result<Redirect> {
    authorize_change(&user, &tenant, &membership).await?;

    if membership.user_id == Some(user.id) {
        invalid!(member => "Anda tidak bisa menangguhkan diri sendiri.");
    }

    let email = membership.email.clone();
    tenants::suspend(&tenant, membership).await?;
    AuditEvent::record_change(&user, &tenant, "member_suspended", email).await?;

    Ok(Redirect::back().with("status", "Anggota ditangguhkan."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    membership: Membership,
) -> laravel::Result<Redirect> {
    authorize_change(&user, &tenant, &membership).await?;

    let email = membership.email.clone();
    tenants::restore(&tenant, membership).await?;
    AuditEvent::record_change(&user, &tenant, "member_restored", email).await?;

    Ok(Redirect::back().with("status", "Anggota dipulihkan."))
}
