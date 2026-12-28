use laravel::auth::{Auth, EmailVerification, MustVerifyEmail, Passwords};
use laravel::db;
use laravel::hash::Password;
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::Timestamp;
use laravel::validation::invalid;
use laravel::{mail, str, url};
use serde::Serialize;

use crate::actions::{account_lifecycle, applications, oauth, social, two_factor};
use crate::http::handlers::password_resets;
use crate::jobs::Notice;
use crate::mail::{AccountExists, PasswordResetLink, SecurityNotice, VerificationLink};
use crate::models::{
    AuditEvent, Membership, MembershipStatus, OauthClient, OauthToken, Passkey, Role, TenantStatus, User,
};

pub async fn suspend(mut user: User) -> laravel::Result<()> {
    update!(user {
        suspended_at: laravel::now()
    })
    .await?;
    oauth::revoke_all(user.id).await?;
    applications::tell_connected(&user, Notice::Suspended).await?;

    AuditEvent::record(user.id, "suspended", None).await
}

pub async fn unsuspend(mut user: User) -> laravel::Result<()> {
    update!(user { suspended_at: None }).await?;
    applications::tell_connected(&user, Notice::Restored).await?;

    AuditEvent::record(user.id, "unsuspended", None).await
}

/// For an account someone else got into: shuts every way in they could have added and signs out
/// every device and application. Only the address is left, which the owner proves by setting a new
/// password through it. `email` puts the owner's address back if it was changed.
pub async fn secure(mut user: User, email: Option<&str>) -> laravel::Result<()> {
    let email = email.map(str::to_lowercase).filter(|email| *email != user.email);

    db::transaction(async |_| {
        // A new hash also ends every browser session and "remember me" cookie.
        update!(user {
            password: str::random(64),
            remember_token: None,
        })
        .await?;
        two_factor::disable(&mut user).await?;
        social::forget_connections(&user).await?;
        Passkey::query().filter(Passkey::user_id.eq(user.id)).delete().await?;
        account_lifecycle::cancel_email_change(user.id).await?;

        if let Some(email) = &email {
            update!(user {
                email: email.clone(),
                email_verified_at: None,
            })
            .await?;
        }

        Ok(())
    })
    .await?;

    oauth::revoke_all(user.id).await?;
    if email.is_some() {
        let changed = vec!["email".to_owned()];
        applications::tell_connected(&user, Notice::Updated { changed }).await?;
    }
    AuditEvent::record(user.id, "account_secured", None).await?;

    notify(
        &user,
        "Akun diamankan oleh pengelola",
        "Semua perangkat dikeluarkan. Password, passkey, login sosial, dan verifikasi dua langkah dihapus. \
         Buat password baru lewat “Lupa password” di halaman masuk.",
    )
    .await
}

pub async fn send_verification_link(verification: &EmailVerification<User>, user: &User) -> laravel::Result<()> {
    if user.has_verified_email() {
        return Ok(());
    }

    let url = verification.url(user)?;
    mail::to(user)
        .queue(VerificationLink {
            app_name: laravel::config().app.name.clone(),
            name: user.name.clone(),
            url,
        })
        .await
}

/// Sends nothing for an unknown address, so the answer never reveals who has an account.
pub async fn send_password_reset_link(passwords: &Passwords<User>, email: &str) -> laravel::Result<()> {
    passwords
        .send_reset_link_with(email, async |user, token| {
            let url = route!(password_resets::create, token = &token, email = email)?;

            mail::to(&user)
                .queue(PasswordResetLink {
                    app_name: laravel::config().app.name.clone(),
                    name: user.name,
                    url,
                })
                .await
        })
        .await
}

/// Tells the owner that something about how their account is protected changed.
pub async fn notify(user: &User, headline: &str, detail: &str) -> laravel::Result<()> {
    mail::to(user)
        .queue(SecurityNotice {
            app_name: laravel::config().app.name.clone(),
            name: user.name.clone(),
            headline: headline.to_owned(),
            detail: detail.to_owned(),
        })
        .await
}

/// Tells the owner their password changed. Passkeys keep working through that, so they are named
/// for the case where someone else added one.
pub async fn announce_new_password(user: &User, headline: &str, detail: &str) -> laravel::Result<()> {
    let has_passkeys = Passkey::query().filter(Passkey::user_id.eq(user.id)).exists().await?;
    let detail = if has_passkeys {
        format!("{detail} Passkey yang terdaftar tetap berlaku: hapus yang tidak Anda kenal di halaman akun.")
    } else {
        detail.to_owned()
    };

    notify(user, headline, &detail).await
}

/// Answers a registration of an address that is taken, by email to its owner. At most once an
/// hour, so the form can't be used to flood an inbox.
pub async fn announce_existing(user: &User) -> laravel::Result<()> {
    let key = format!("account-exists:{}", user.id);
    if rate_limit::attempt(&key, Limit::per_hour(1)).await?.is_err() {
        return Ok(());
    }

    mail::to(user)
        .queue(AccountExists {
            app_name: laravel::config().app.name.clone(),
            name: user.name.clone(),
            url: url::to("/login"),
            reset_url: url::to("/forgot-password"),
        })
        .await
}

/// Asks for the password again before something that could hand the account to someone else, or
/// destroy it. An unlocked screen is not enough.
pub async fn confirm_password(auth: &Auth<User>, user: &User, password: &Password) -> laravel::Result<()> {
    if user.password.is_none() {
        invalid!(current_password => "Buat password dulu lewat \"Lupa password\", lalu coba lagi.");
    }
    rate_limit::attempt(&format!("confirm-password:{}", user.id), Limit::per_minute(5)).await??;
    if auth.validate(&user.email, password).await?.is_none() {
        invalid!(current_password => "Password sekarang salah.");
    }

    Ok(())
}

/// What a person's own account page reports. Work done inside a tenant is in that tenant's log.
const SECURITY_ACTIONS: [&str; 19] = [
    "register",
    "login",
    "logout",
    "login_failed",
    "password_changed",
    "password_reset",
    "email_changed",
    "passkey_added",
    "passkey_removed",
    "social_linked",
    "social_unlinked",
    "mfa_enabled",
    "mfa_disabled",
    "mfa_failed",
    "mfa_recovery_used",
    "mfa_recovery_regenerated",
    "mfa_reset",
    "account_secured",
    "unsuspended",
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedApplication {
    name: String,
    code: Option<String>,
    url: Option<String>,
    last_used_at: Timestamp,
}

#[derive(Serialize)]
pub struct Organization {
    name: String,
    slug: String,
    role: Role,
    status: TenantStatus,
}

/// The applications that can still act for the user, most recently used first.
pub async fn connected_applications(user: &User) -> laravel::Result<Vec<ConnectedApplication>> {
    let tokens = OauthToken::query()
        .filter(
            OauthToken::user_id.eq(user.id)
                & OauthToken::revoked_at.is_null()
                & OauthToken::refresh_expires_at.gt(laravel::now()),
        )
        .order_by(OauthToken::id.desc())
        .get()
        .await?;
    let clients = OauthClient::query()
        .filter(OauthClient::id.is_in(tokens.iter().map(|token| token.oauth_client_id).collect::<Vec<_>>()))
        .get()
        .await?;

    let mut seen = Vec::new();
    Ok(tokens
        .iter()
        .filter_map(|token| {
            let client = clients.iter().find(|client| client.id == token.oauth_client_id)?;
            if seen.contains(&client.id) {
                return None;
            }
            seen.push(client.id);

            Some(ConnectedApplication {
                name: client.name.clone(),
                code: client.app_code.clone(),
                url: client.launch_url.clone(),
                last_used_at: token.created_at,
            })
        })
        .collect())
}

pub async fn organizations(user: &User) -> laravel::Result<Vec<Organization>> {
    let memberships = Membership::query()
        .with(Membership::tenant)
        .filter(Membership::user_id.eq(user.id) & Membership::status.eq(MembershipStatus::Active))
        .order_by(Membership::id.asc())
        .get()
        .await?;

    Ok(memberships
        .into_iter()
        .map(|membership| Organization {
            name: membership.tenant.name.clone(),
            slug: membership.tenant.slug.clone(),
            role: membership.role,
            status: membership.tenant.status,
        })
        .collect())
}

pub async fn security_activity(user: &User) -> laravel::Result<Vec<AuditEvent>> {
    AuditEvent::query()
        .filter(AuditEvent::user_id.eq(Some(user.id)) & AuditEvent::action.is_in(SECURITY_ACTIONS.map(str::to_owned)))
        .order_by(AuditEvent::id.desc())
        .limit(15)
        .get()
        .await
}

/// Wrong passwords and codes aimed at this account in the last 30 days.
pub async fn failed_attempts(user: &User) -> laravel::Result<u64> {
    AuditEvent::query()
        .filter(
            AuditEvent::user_id.eq(Some(user.id))
                & AuditEvent::action.is_in(["login_failed", "mfa_failed"].map(str::to_owned))
                & AuditEvent::created_at.gt(laravel::now() - 30_i64.days()),
        )
        .count()
        .await
}

pub async fn password_changed_at(user: &User) -> laravel::Result<Option<Timestamp>> {
    let event = AuditEvent::query()
        .filter(
            AuditEvent::user_id.eq(Some(user.id))
                & AuditEvent::action.is_in(["password_changed", "password_reset"].map(str::to_owned)),
        )
        .order_by(AuditEvent::id.desc())
        .limit(1)
        .get()
        .await?;

    Ok(event.into_iter().next().map(|event| event.created_at))
}
