use laravel::auth::{EmailVerification, InvalidVerificationLink, MustVerifyEmail};
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::url::InvalidSignature;

use crate::actions::accounts;
use crate::http::handlers::tenants;
use crate::models::User;

#[laravel::auth::page(verification_notice)]
pub async fn show(Authenticated(user): Authenticated<User>) -> Response {
    if user.has_verified_email() {
        return Redirect::intended(tenants::index, ()).into_response();
    }

    inertia::render("auth/VerifyEmail", props! { email => &user.email }).into_response()
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    verification: EmailVerification<User>,
) -> laravel::Result<Redirect> {
    if user.has_verified_email() {
        return Ok(Redirect::intended(tenants::index, ()));
    }

    accounts::send_verification_link(&verification, &user).await?;

    Ok(Redirect::back().with("status", "Tautan verifikasi baru sudah dikirim."))
}

#[laravel::auth::page(verify_email)]
pub async fn update(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if let Err(error) = verification.verify().await {
        if error.is::<InvalidSignature>() || error.is::<InvalidVerificationLink>() {
            return Ok(Redirect::to("/verify-email")
                .with("status", "Tautan verifikasi tidak berlaku. Silakan minta yang baru."));
        }

        return Err(error);
    }

    Ok(Redirect::intended(tenants::index, ()).with("status", "Email Anda sudah terverifikasi."))
}
