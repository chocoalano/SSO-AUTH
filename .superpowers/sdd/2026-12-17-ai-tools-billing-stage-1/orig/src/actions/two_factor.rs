//! The second step of signing in: codes from an authenticator app, with recovery codes behind them.

use laravel::db::{self, Json};
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str;

use crate::actions::accounts::notify;
use crate::actions::oauth::{self, fingerprint};
use crate::config::security::Security;
use crate::models::{AuditEvent, Membership, MembershipStatus, Role, User};
use crate::support::totp;

pub enum Factor {
    Totp,
    Recovery,
}

/// Whether the platform wants this account protected, should it manage a tenant, and it isn't.
pub fn is_required(user: &User) -> bool {
    laravel::config().section::<Security>().mfa_required_for_admins && !user.has_two_factor()
}

/// Whether to tell the person they have to set it up.
pub async fn is_owed_by(user: &User) -> laravel::Result<bool> {
    if !is_required(user) {
        return Ok(false);
    }

    Membership::query()
        .filter(
            Membership::user_id.eq(user.id)
                & Membership::status.eq(MembershipStatus::Active)
                & Membership::role.is_in(vec![Role::Owner, Role::Admin]),
        )
        .exists()
        .await
}

/// For someone who lost both their authenticator and their recovery codes. Only the operator,
/// who can check who is asking, may do this.
pub async fn reset(mut user: User) -> laravel::Result<()> {
    disable(&mut user).await?;
    oauth::revoke_all(user.id).await?;
    AuditEvent::record(user.id, "mfa_reset", None).await?;

    notify(
        &user,
        "Verifikasi dua langkah direset",
        &format!(
            "Pengelola {} mematikan verifikasi dua langkah akun Anda. Aktifkan lagi dari halaman akun.",
            laravel::config().app.name
        ),
    )
    .await
}

/// Stores a new secret for an authenticator to read. A working one is left alone.
pub async fn begin_setup(user: &mut User) -> laravel::Result<()> {
    if !user.has_two_factor() {
        update!(user {
            two_factor_secret: totp::generate_secret()
        })
        .await?;
    }

    Ok(())
}

/// Turns two-factor on once the authenticator proves it holds the secret, returning the recovery
/// codes, which are never readable again.
pub async fn confirm(user: &mut User, code: &str) -> laravel::Result<Option<Vec<String>>> {
    if user.has_two_factor() || !use_totp(user, &normalized(code)).await? {
        return Ok(None);
    }

    update!(user {
        two_factor_confirmed_at: laravel::now()
    })
    .await?;

    Ok(Some(regenerate_codes(user).await?))
}

pub async fn regenerate_codes(user: &mut User) -> laravel::Result<Vec<String>> {
    let codes: Vec<String> = (0..8).map(|_| recovery_code()).collect();
    let hashes: Vec<String> = codes.iter().map(|code| fingerprint(&normalized(code))).collect();
    update!(user {
        two_factor_recovery_codes: Json(hashes)
    })
    .await?;

    Ok(codes)
}

pub async fn disable(user: &mut User) -> laravel::Result<()> {
    update!(user {
        two_factor_secret: None,
        two_factor_confirmed_at: None,
        two_factor_recovery_codes: None,
        two_factor_last_step: None,
    })
    .await?;

    Ok(())
}

/// Checks a code from someone already past the password. Tries are counted per account, so
/// switching networks buys no extra guesses, and a right code starts the count again.
pub async fn check(user: &User, code: &str, ip: Option<String>) -> laravel::Result<Option<Factor>> {
    let limits = [
        (format!("two-factor:{}:minute", user.id), Limit::per_minute(5)),
        (format!("two-factor:{}:hour", user.id), Limit::per_hour(20)),
    ];
    // Counted before the code is looked at, or guesses sent all at once would all get through...
    for (key, limit) in &limits {
        rate_limit::attempt(key, *limit).await??;
    }

    if let Some(factor) = redeem(user, &normalized(code)).await? {
        for (key, _) in &limits {
            rate_limit::clear(key).await?;
        }
        if matches!(factor, Factor::Recovery) {
            AuditEvent::record(user.id, "mfa_recovery_used", ip).await?;
            notify(
                user,
                "Kode cadangan dipakai",
                "Salah satu kode cadangan verifikasi dua langkah baru saja dipakai.",
            )
            .await?;
        }

        return Ok(Some(factor));
    }

    let mut is_exhausted = false;
    for (key, limit) in &limits {
        is_exhausted |= rate_limit::check(key, *limit).await?.is_err();
    }
    AuditEvent::record(user.id, "mfa_failed", ip).await?;

    let warning = format!("two-factor:{}:warned", user.id);
    if is_exhausted && rate_limit::attempt(&warning, Limit::per_hour(1)).await?.is_ok() {
        notify(
            user,
            "Banyak kode verifikasi yang salah",
            "Seseorang berulang kali memasukkan kode yang salah. Artinya password Anda sudah diketahui.",
        )
        .await?;
    }

    Ok(None)
}

/// Spends the code if it is a good one.
async fn redeem(user: &User, code: &str) -> laravel::Result<Option<Factor>> {
    let is_from_authenticator = code.len() == 6 && code.bytes().all(|byte| byte.is_ascii_digit());

    Ok(if is_from_authenticator {
        use_totp(user, code).await?.then_some(Factor::Totp)
    } else {
        use_recovery_code(user, code).await?.then_some(Factor::Recovery)
    })
}

fn recovery_code() -> String {
    let code = str::random(10).to_lowercase();

    format!("{}-{}", &code[..5], &code[5..])
}

/// People type codes with spaces, dashes and capitals.
fn normalized(code: &str) -> String {
    code.chars()
        .filter(|character| !character.is_whitespace() && *character != '-')
        .collect::<String>()
        .to_lowercase()
}

/// Accepts the code and records its time step in one statement, so two requests can't both use it.
async fn use_totp(user: &User, code: &str) -> laravel::Result<bool> {
    let Some(secret) = &user.two_factor_secret else {
        return Ok(false);
    };
    let Some(step) = totp::matching_step(secret, code, laravel::now().timestamp().as_second()) else {
        return Ok(false);
    };

    let is_unused = User::two_factor_last_step.is_null() | User::two_factor_last_step.lt(step);
    let claimed = update!(User::query().filter(User::id.eq(user.id) & is_unused) {
        two_factor_last_step: step,
    })
    .await?;

    Ok(claimed == 1)
}

async fn use_recovery_code(user: &User, code: &str) -> laravel::Result<bool> {
    let hash = fingerprint(code);

    db::transaction(async |_| {
        let mut user = User::query()
            .filter(User::id.eq(user.id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        let mut codes = user
            .two_factor_recovery_codes
            .as_ref()
            .map(|codes| codes.0.clone())
            .unwrap_or_default();
        let Some(position) = codes.iter().position(|stored| *stored == hash) else {
            return Ok(false);
        };

        codes.remove(position);
        update!(user {
            two_factor_recovery_codes: Json(codes)
        })
        .await?;

        Ok(true)
    })
    .await
}
