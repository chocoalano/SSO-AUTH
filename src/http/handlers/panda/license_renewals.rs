use laravel::prelude::*;

use super::agreed;
use crate::actions::panda_orders;
use crate::models::{Edition, PandaLicense, PandaLicensePolicy, User};

#[laravel::input]
#[validate(authorize(PandaLicensePolicy::manage, route("panda_license")))]
pub struct Renewal {
    /// Only another one than before once the license has ended.
    edition: Option<Edition>,
    months: Option<i64>,
    accepted: Option<bool>,
    terms: Option<u64>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<Renewal>,
) -> laravel::Result<Redirect> {
    let terms = agreed(form.accepted, form.terms).await?;
    let edition = form.edition.unwrap_or(panda_license.edition);
    let months = form.months.unwrap_or_default();
    let order = panda_orders::renew(&user, &panda_license, edition, months, &terms).await?;

    Ok(Redirect::to(panda_orders::page_of(&order)))
}
