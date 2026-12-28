use laravel::model::{create, update};

use crate::actions::oauth;
use crate::models::{AuditEvent, SocialAccount, User};
use crate::social::{Identity, Network};

pub enum SignIn {
    Known(Box<User>),
    /// The provider vouches for no email, so we have to ask and confirm one.
    NeedsEmail(Identity),
    /// The address already belongs to a user tied to a different account at the same provider.
    Conflict,
}

pub async fn sign_in(identity: Identity) -> laravel::Result<SignIn> {
    if let Some(account) = find(&identity).await? {
        return Ok(SignIn::Known(Box::new(User::find_or_fail(account.user_id).await?)));
    }

    let Some(email) = identity.email.as_deref().filter(|_| identity.email_verified) else {
        return Ok(SignIn::NeedsEmail(identity));
    };

    let user = match User::first_where(User::email.eq(email)).await? {
        Some(user) if user.is_suspended() => return Ok(SignIn::Known(Box::new(user))),
        Some(user) => {
            let user = claim(user).await?;
            if connected(&user, identity.network).await?.is_some() {
                return Ok(SignIn::Conflict);
            }
            user
        }
        None => {
            let name = identity
                .name
                .as_deref()
                .unwrap_or_else(|| email.split('@').next().unwrap_or(email));
            let user = create!(User {
                name: name.chars().take(255).collect::<String>(),
                email,
                email_verified_at: laravel::now(),
            })
            .await?;
            AuditEvent::record(user.id, "register", None).await?;
            user
        }
    };
    attach(&user, &identity).await?;

    Ok(SignIn::Known(Box::new(user)))
}

/// Someone proved they own an unverified account's address. Whatever was set up on it before may
/// belong to whoever typed that address in, so none of it survives.
pub async fn claim(mut user: User) -> laravel::Result<User> {
    if user.email_verified_at.is_some() {
        return Ok(user);
    }

    update!(user {
        password: None,
        email_verified_at: laravel::now()
    })
    .await?;
    forget_connections(&user).await?;
    oauth::revoke_all(user.id).await?;

    Ok(user)
}

pub async fn forget_connections(user: &User) -> laravel::Result<()> {
    SocialAccount::query()
        .filter(SocialAccount::user_id.eq(user.id))
        .delete()
        .await?;

    Ok(())
}

/// Registers someone whose provider gave no verified address. The account stays unverified until
/// they follow the link we send.
pub async fn register(identity: &Identity, name: &str, email: &str) -> laravel::Result<User> {
    let user = create!(User { name, email }).await?;
    attach(&user, identity).await?;
    AuditEvent::record(user.id, "register", None).await?;

    Ok(user)
}

/// Adds a provider to a signed-in user, or says why it can't be added.
pub async fn link(user: &User, identity: &Identity) -> laravel::Result<Option<String>> {
    let label = identity.network.label();

    if let Some(account) = find(identity).await? {
        return Ok((account.user_id != user.id).then(|| {
            format!(
                "Akun {label} itu sudah terhubung ke pengguna {} lain.",
                laravel::config().app.name
            )
        }));
    }
    if connected(user, identity.network).await?.is_some() {
        return Ok(Some(format!("Putuskan dulu akun {label} yang sekarang terhubung.")));
    }
    attach(user, identity).await?;
    AuditEvent::record(user.id, "social_linked", None).await?;

    Ok(None)
}

/// Removes a provider, unless it is the only way left to sign in.
pub async fn unlink(user: &User, network: Network) -> laravel::Result<bool> {
    let Some(account) = connected(user, network).await? else {
        return Ok(true);
    };
    let count = SocialAccount::query()
        .filter(SocialAccount::user_id.eq(user.id))
        .count()
        .await?;
    if user.password.is_none() && count == 1 {
        return Ok(false);
    }

    account.delete().await?;
    AuditEvent::record(user.id, "social_unlinked", None).await?;

    Ok(true)
}

pub async fn connected(user: &User, network: Network) -> laravel::Result<Option<SocialAccount>> {
    SocialAccount::first_where(SocialAccount::user_id.eq(user.id) & SocialAccount::provider.eq(network.key())).await
}

async fn find(identity: &Identity) -> laravel::Result<Option<SocialAccount>> {
    SocialAccount::first_where(
        SocialAccount::provider.eq(identity.network.key()) & SocialAccount::provider_user_id.eq(&identity.id),
    )
    .await
}

async fn attach(user: &User, identity: &Identity) -> laravel::Result<()> {
    create!(SocialAccount {
        user_id: user.id,
        provider: identity.network.key(),
        provider_user_id: &identity.id,
    })
    .await?;

    Ok(())
}
