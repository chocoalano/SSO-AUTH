//! Who is on the support team. Only someone with the server may decide that, so there is no page
//! for it, as with `admins:grant`.

use laravel::console::{Console, command};
use laravel::model::update;

use crate::actions::accounts::notify;
use crate::models::{AuditEvent, ClosedBy, SupportRole, User};
use crate::tenancy::support::{alerts, changes, operation_approvals, session};

/// Give a user a role in support access: operator, approver or admin. Giving another changes it.
#[command("support:grant")]
async fn grant(email: String, role: String, console: &mut Console) -> laravel::Result<u8> {
    let Some(role) = SupportRole::from_name(&role) else {
        console.error("Peran harus operator, approver, atau admin.");

        return Ok(1);
    };
    let Some(mut user) = find(&email, console).await? else {
        return Ok(1);
    };
    if user.email_verified_at.is_none() {
        console.error(format!("{email} belum diverifikasi."));

        return Ok(1);
    }

    update!(user {
        support_role: Some(role)
    })
    .await?;
    AuditEvent::record_own(Some(user.id), "support_role_granted", role.name()).await?;
    notify(
        &user,
        "Akun Anda mendapat peran dukungan",
        "Anda sekarang bisa membuka akses dukungan ke database tenant. Bila ini tidak Anda harapkan, hubungi pengelola server.",
    )
    .await?;

    console.success(format!("{email} sekarang {}.", role.name()));
    if !user.has_two_factor() {
        console.info(
            "Verifikasi dua langkah belum aktif. Akses dukungan baru terbuka setelah diaktifkan dari halaman akun.",
        );
    }

    Ok(0)
}

/// Take a user's support role away.
#[command("support:revoke")]
async fn revoke(email: String, console: &mut Console) -> laravel::Result<u8> {
    let Some(mut user) = find(&email, console).await? else {
        return Ok(1);
    };
    let Some(role) = user.support_role else {
        console.info(format!("{email} tidak punya peran dukungan."));

        return Ok(0);
    };

    update!(user {
        support_role: None::<SupportRole>
    })
    .await?;
    AuditEvent::record_own(Some(user.id), "support_role_revoked", role.name()).await?;
    let closed = session::close_all_of(user.id, ClosedBy::Admin).await?;
    console.success(format!("{email} bukan lagi {}.", role.name()));
    if closed > 0 {
        console.info(format!("{closed} sesi yang masih terbuka ditutup."));
    }

    Ok(0)
}

async fn find(email: &str, console: &mut Console) -> laravel::Result<Option<User>> {
    let user = User::first_where(User::email.eq(email.to_lowercase())).await?;

    if user.is_none() {
        console.error(format!("Tidak ada user dengan email {email}."));
    }

    Ok(user)
}

/// Close the support sessions whose hour is over.
#[command("support:expire-sessions")]
async fn expire_sessions(console: &mut Console) -> laravel::Result<()> {
    let closed = session::expire_due().await?;
    if closed > 0 {
        console.line(format!("{closed} sesi ditutup karena waktunya habis."));
    }
    let expired = changes::expire_due().await?;
    if expired > 0 {
        console.line(format!("{expired} usul perubahan kedaluwarsa."));
    }
    let lapsed = operation_approvals::expire_due().await?;
    if lapsed > 0 {
        console.line(format!("{lapsed} permintaan persetujuan operasi kedaluwarsa."));
    }

    Ok(())
}

/// Tell each tenant's owners what read-only support sessions did since the last summary.
#[command("support:digest")]
async fn digest(console: &mut Console) -> laravel::Result<()> {
    let told = alerts::daily_digest().await?;
    console.line(format!("{told} tenant diberi ringkasan."));

    Ok(())
}
