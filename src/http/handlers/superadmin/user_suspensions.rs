use laravel::prelude::*;

use crate::actions::accounts;
use crate::http::handlers::superadmin::{Justification, protect};
use crate::models::{AuditEvent, User};

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    user: User,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    protect(&user)?;
    let email = user.email.clone();
    accounts::suspend(user).await?;
    AuditEvent::record_admin(&admin, None, "admin_user_suspended", &email, &why.reason).await?;

    Ok(Redirect::back().with("status", format!("{email} ditangguhkan.")))
}

pub async fn destroy(
    Authenticated(admin): Authenticated<User>,
    user: User,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    protect(&user)?;
    let email = user.email.clone();
    accounts::unsuspend(user).await?;
    AuditEvent::record_admin(&admin, None, "admin_user_restored", &email, &why.reason).await?;

    Ok(Redirect::back().with("status", format!("{email} aktif kembali.")))
}
