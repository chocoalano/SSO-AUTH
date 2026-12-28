use laravel::prelude::*;

use crate::actions::two_factor;
use crate::http::handlers::superadmin::{Justification, protect};
use crate::models::{AuditEvent, User};

pub async fn destroy(
    Authenticated(admin): Authenticated<User>,
    user: User,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    protect(&user)?;
    let email = user.email.clone();
    two_factor::reset(user).await?;
    AuditEvent::record_admin(&admin, None, "admin_user_mfa_reset", &email, &why.reason).await?;

    Ok(Redirect::back().with("status", format!("Verifikasi dua langkah {email} direset.")))
}
