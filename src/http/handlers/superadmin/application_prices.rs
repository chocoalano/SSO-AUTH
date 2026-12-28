use laravel::prelude::*;

use crate::actions::billing;
use crate::http::handlers::superadmin::applications::{AppParam, find};
use crate::models::{AuditEvent, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Price {
    /// Rupiah a month; zero makes the application free.
    #[validate(
        min_value(0).message("Harga tidak boleh negatif."),
        max_value(1_000_000_000).message("Harga terlalu besar.")
    )]
    amount: i64,
    /// AI credits a month; left out, the application keeps the quota it had.
    #[validate(
        min_value(0).message("Kuota tidak boleh negatif."),
        max_value(1_000_000_000).message("Kuota terlalu besar.")
    )]
    monthly_credits: Option<i64>,
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
}

pub async fn update(
    Authenticated(admin): Authenticated<User>,
    Params(params): Params<AppParam>,
    Valid(price): Valid<Price>,
) -> laravel::Result<Redirect> {
    let app = find(&params.app).await?;
    billing::set_terms(&app.code, price.amount, price.monthly_credits).await?;
    let target = format!("{}: Rp{} per bulan", app.code, price.amount);
    AuditEvent::record_admin(&admin, None, "admin_application_priced", target, &price.reason).await?;

    Ok(Redirect::back().with("status", format!("Harga {} disimpan.", app.code)))
}
