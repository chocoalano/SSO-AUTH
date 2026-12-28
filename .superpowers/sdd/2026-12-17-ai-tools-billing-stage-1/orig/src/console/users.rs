use laravel::console::{Console, command};
use laravel::validation::{Validate, ValidationError};

use crate::actions::{account_lifecycle, accounts, two_factor};
use crate::models::User;

/// Block a user from this server and every application.
#[command("users:suspend")]
async fn suspend(email: String, console: &mut Console) -> laravel::Result<u8> {
    let Some(user) = find(&email, console).await? else {
        return Ok(1);
    };

    accounts::suspend(user).await?;
    console.success(format!("{email} ditangguhkan."));

    Ok(0)
}

/// Let a suspended user sign in again.
#[command("users:unsuspend")]
async fn unsuspend(email: String, console: &mut Console) -> laravel::Result<u8> {
    let Some(user) = find(&email, console).await? else {
        return Ok(1);
    };

    accounts::unsuspend(user).await?;
    console.success(format!("{email} aktif kembali."));

    Ok(0)
}

/// Erase an account, for a request to be forgotten or the end of a contract.
#[command("users:delete")]
async fn delete(
    email: String,
    /// Required: deleting can't be undone.
    #[arg(long)]
    yes: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(user) = find(&email, console).await? else {
        return Ok(1);
    };
    if !yes {
        console.error("Penghapusan tidak bisa dibatalkan. Ulangi dengan --yes.");

        return Ok(1);
    }

    account_lifecycle::delete(user).await?;
    console.success(format!("Akun {email} dihapus."));

    Ok(0)
}

#[derive(Validate)]
struct Address {
    #[validate(required, email, max_length(255))]
    email: String,
}

/// Take an account back from someone who got into it.
#[command("users:secure")]
async fn secure(
    email: String,
    /// The owner's real address, if it was changed.
    #[arg(long = "email")]
    new_email: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(user) = find(&email, console).await? else {
        return Ok(1);
    };
    if let Some(new_email) = &new_email {
        // Checked before anything changes: a mistyped address would leave nobody able to get in.
        match (Address {
            email: new_email.clone(),
        })
        .validate()
        .await
        {
            Ok(()) => {}
            Err(ValidationError::Invalid(_)) => {
                console.error(format!("`{new_email}` bukan alamat email."));

                return Ok(1);
            }
            Err(ValidationError::Failed(error)) => return Err(error),
        }
        let taken = User::first_where(User::email.eq(new_email.to_lowercase())).await?;
        if taken.is_some_and(|other| other.id != user.id) {
            console.error(format!("{new_email} sudah dipakai akun lain."));

            return Ok(1);
        }
    }

    accounts::secure(user, new_email.as_deref()).await?;
    console.success("Akun diamankan. Pemiliknya perlu membuat password baru lewat \"Lupa password\".");

    Ok(0)
}

/// Turn off two-step verification for someone locked out of their authenticator.
#[command("users:reset-mfa")]
async fn reset_two_factor(email: String, console: &mut Console) -> laravel::Result<u8> {
    let Some(user) = find(&email, console).await? else {
        return Ok(1);
    };

    two_factor::reset(user).await?;
    console.success(format!("Verifikasi dua langkah {email} direset."));

    Ok(0)
}

async fn find(email: &str, console: &mut Console) -> laravel::Result<Option<User>> {
    let user = User::first_where(User::email.eq(email.to_lowercase())).await?;

    if user.is_none() {
        console.error(format!("Tidak ada user dengan email {email}."));
    }

    Ok(user)
}
