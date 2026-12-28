//! Who runs the platform. Only someone with the server may decide that, so there is no page for it.

use laravel::console::{Console, command};
use laravel::model::update;

use crate::actions::accounts::notify;
use crate::models::{AuditEvent, User};

/// Open the superadmin panel to a user.
#[command("admins:grant")]
async fn grant(email: String, console: &mut Console) -> laravel::Result<u8> {
    let Some(mut user) = find(&email, console).await? else {
        return Ok(1);
    };
    if user.email_verified_at.is_none() {
        console.error(format!("{email} belum diverifikasi."));

        return Ok(1);
    }

    update!(user {
        superadmin_at: laravel::now()
    })
    .await?;
    AuditEvent::record(user.id, "superadmin_granted", None).await?;
    notify(
        &user,
        "Akun Anda menjadi superadmin",
        "Anda sekarang bisa membuka panel superadmin. Bila ini tidak Anda harapkan, hubungi pengelola server.",
    )
    .await?;

    console.success(format!("{email} sekarang superadmin."));
    if !user.has_two_factor() {
        console.info("Verifikasi dua langkah belum aktif. Panel baru terbuka setelah diaktifkan dari halaman akun.");
    }

    Ok(0)
}

/// Close the superadmin panel to a user.
#[command("admins:revoke")]
async fn revoke(email: String, console: &mut Console) -> laravel::Result<u8> {
    let Some(mut user) = find(&email, console).await? else {
        return Ok(1);
    };

    update!(user { superadmin_at: None }).await?;
    AuditEvent::record(user.id, "superadmin_revoked", None).await?;
    console.success(format!("{email} bukan lagi superadmin."));

    Ok(0)
}

/// List the superadmins.
#[command("admins:list")]
async fn list(console: &mut Console) -> laravel::Result<()> {
    let admins = User::query()
        .filter(User::superadmin_at.is_not_null())
        .order_by(User::id.asc())
        .get()
        .await?;

    if admins.is_empty() {
        console.line("Belum ada superadmin. Angkat dengan admins:grant <email>.");
    }
    for admin in admins {
        let protection = if admin.has_two_factor() {
            "verifikasi dua langkah aktif"
        } else {
            "verifikasi dua langkah belum aktif"
        };
        console.line(format!("{}  {}  ({protection})", admin.email, admin.name));
    }

    Ok(())
}

async fn find(email: &str, console: &mut Console) -> laravel::Result<Option<User>> {
    let user = User::first_where(User::email.eq(email.to_lowercase())).await?;

    if user.is_none() {
        console.error(format!("Tidak ada user dengan email {email}."));
    }

    Ok(user)
}
