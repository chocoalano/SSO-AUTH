use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;

use crate::actions::{accounts, panda_licenses, panda_refunds};
use crate::models::{AuditEvent, BankAccount, PandaLicense, PandaLicensePolicy, PandaRefund, User};

#[laravel::input]
#[validate(authorize(PandaLicensePolicy::manage, route("panda_license")))]
pub struct RefundForm {
    #[validate(required.message("Tulis nama banknya."), max_length(60).message("Paling banyak :max karakter."))]
    bank: String,
    #[validate(
        required.message("Tulis nomor rekeningnya."),
        max_length(40).message("Paling banyak :max karakter.")
    )]
    account_number: String,
    #[validate(
        required.message("Tulis nama pemilik rekeningnya."),
        max_length(120).message("Paling banyak :max karakter.")
    )]
    account_holder: String,
    #[validate(max_length(1000).message("Paling banyak :max karakter."))]
    reason: Option<String>,
    #[validate(required.message(":Attribute wajib diisi."), label = "password sekarang")]
    current_password: Password,
}

impl RefundForm {
    fn account(&self) -> BankAccount {
        BankAccount {
            bank: self.bank.trim().to_owned(),
            number: self.account_number.trim().to_owned(),
            holder: self.account_holder.trim().to_owned(),
        }
    }
}

pub async fn store(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<RefundForm>,
) -> laravel::Result<Redirect> {
    accounts::confirm_password(&auth, &user, &form.current_password).await?;
    panda_refunds::request(&user, &panda_license, &form.account(), form.reason.as_deref()).await?;
    record(&user, "panda_refund_requested", &panda_license).await?;

    Ok(Redirect::back().with("status", "Refund diajukan. Kami kabari lewat email."))
}

/// Corrects the bank account.
pub async fn update(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<RefundForm>,
) -> laravel::Result<Redirect> {
    let refund = open_refund(&user, &panda_license).await?;
    accounts::confirm_password(&auth, &user, &form.current_password).await?;
    panda_refunds::correct(&refund, &form.account()).await?;
    record(&user, "panda_refund_corrected", &panda_license).await?;

    Ok(Redirect::back().with("status", "Rekening tujuan disimpan."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    panda_license: PandaLicense,
) -> laravel::Result<Redirect> {
    let refund = open_refund(&user, &panda_license).await?;
    panda_refunds::withdraw(&refund).await?;
    record(&user, "panda_refund_withdrawn", &panda_license).await?;

    Ok(Redirect::back().with("status", "Permintaan refund ditarik."))
}

/// The request this person made, not one by whoever held the license before.
async fn open_refund(user: &User, license: &PandaLicense) -> laravel::Result<PandaRefund> {
    user.authorize(PandaLicensePolicy::manage, license).await?;

    panda_refunds::open_for(license.id)
        .await?
        .filter(|refund| refund.user_id == Some(user.id))
        .or_abort(404)
}

async fn record(user: &User, action: &str, license: &PandaLicense) -> laravel::Result<()> {
    AuditEvent::record_own(Some(user.id), action, panda_licenses::described(license)).await
}
