use laravel::prelude::*;

use crate::actions::catalog as offer;
use crate::http::handlers::superadmin::Justification;
use crate::http::handlers::superadmin::applications::{AppParam, find};
use crate::models::{AuditEvent, User};

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    Params(params): Params<AppParam>,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let app = find(&params.app).await?;
    let code = app.code.clone();
    offer::retire(app).await?;
    AuditEvent::record_admin(&admin, None, "admin_application_retired", &code, &why.reason).await?;

    Ok(Redirect::back().with("status", format!("{code} tidak ditawarkan lagi.")))
}

pub async fn destroy(
    Authenticated(admin): Authenticated<User>,
    Params(params): Params<AppParam>,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let app = find(&params.app).await?;
    let code = app.code.clone();
    offer::restore(app).await?;
    AuditEvent::record_admin(&admin, None, "admin_application_restored", &code, &why.reason).await?;

    Ok(Redirect::back().with("status", format!("{code} ditawarkan lagi.")))
}
