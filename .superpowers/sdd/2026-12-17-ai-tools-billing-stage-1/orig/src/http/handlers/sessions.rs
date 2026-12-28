use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

use crate::actions::oauth;
use crate::http::handlers::two_factor_challenges;
use crate::models::{AuditEvent, User};
use crate::social;

#[laravel::input]
#[validate(anyone)]
pub struct Credentials {
    #[transform(lowercase)]
    #[validate(
        required.message(":Attribute wajib diisi."),
        email.message("Masukkan alamat email yang valid."),
        label = "email"
    )]
    email: String,
    #[validate(required.message(":Attribute wajib diisi."), label = "password")]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::auth::page(login)]
pub async fn create() -> Page {
    inertia::render("auth/Login", props! { providers => social::choices() })
}

pub async fn store(auth: Auth<User>, session: Session, form: ValidRequest<Credentials>) -> laravel::Result<Redirect> {
    let ip = form.request().ip().to_string();
    let key = format!("login:{}|{ip}", form.email);
    // Failures from one machine, or it could try a password on every email it knows...
    let address_limit = Limit::per(30, 10.minutes());
    let address_key = format!("login:{ip}");

    // Counted before the password is looked at, or guesses sent all at once would all get through...
    rate_limit::attempt(&format!("login-burst:{ip}"), Limit::per_minute(120)).await??;
    rate_limit::attempt(&key, Limit::per_minute(5)).await??;
    rate_limit::check(&address_key, address_limit).await??;
    // And per account, or one password could be guessed from many machines at once.
    if rate_limit::attempt(&account_key(&form.email), Limit::per_hour(30))
        .await?
        .is_err()
    {
        invalid!(email => "Terlalu banyak percobaan untuk email ini. Coba lagi nanti, atau atur ulang password.");
    }

    let Some(user) = auth.validate(&form.email, &form.password).await? else {
        rate_limit::hit(&address_key, address_limit).await?;
        // Looked up for every failure, so the answer takes as long whether or not the account exists.
        let aimed_at = User::first_where(User::email.eq(&form.email)).await?;
        AuditEvent::record_failed_login(aimed_at.map(|user| user.id), &form.email, ip).await?;

        invalid!(email => "Email atau password salah.");
    };

    if user.is_suspended() {
        AuditEvent::record_failed_login(Some(user.id), &form.email, ip).await?;

        invalid!(email => "Akun ini sedang ditangguhkan.");
    }

    rate_limit::clear(&key).await?;
    rate_limit::clear(&account_key(&form.email)).await?;

    two_factor_challenges::sign_in(&auth, &session, &user, form.remember, Some(ip)).await
}

pub fn account_key(email: &str) -> String {
    format!("login-account:{email}")
}

pub async fn destroy(auth: Auth<User>) -> laravel::Result<Redirect> {
    if let Some(user) = auth.user().await? {
        oauth::revoke_all(user.id).await?;
        AuditEvent::record(user.id, "logout", None).await?;
    }

    auth.logout().await?;
    inertia::clear_history()?;

    Ok(Redirect::to("/login"))
}
