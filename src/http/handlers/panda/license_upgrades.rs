use laravel::prelude::*;

use super::agreed;
use crate::actions::panda_orders;
use crate::models::{PandaLicense, PandaLicensePolicy, User};

#[laravel::input]
#[validate(authorize(PandaLicensePolicy::manage, route("panda_license")))]
pub struct Agreement {
    accepted: Option<bool>,
    terms: Option<u64>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<Agreement>,
) -> laravel::Result<Redirect> {
    let terms = agreed(form.accepted, form.terms).await?;
    let order = panda_orders::upgrade(&user, &panda_license, &terms).await?;

    Ok(Redirect::to(panda_orders::page_of(&order)))
}
