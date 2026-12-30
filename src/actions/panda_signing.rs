//! The keys that sign answers about Panda Panel licenses. They are apart from the OpenID keys: the
//! package carries the public halves with it, so these outlive any one release.

use laravel::db;
use laravel::model::{create, update};
use laravel::str;
use serde_json::Value;

use crate::models::{KeyRole, PandaSigningKey};
use crate::support::jws;

/// The `typ` of a signed answer, so that nothing else signed here passes for one.
pub const PERMIT: &str = "panda-license+jwt";

/// The active key and then the standby, made the first time they are needed.
pub async fn keys() -> laravel::Result<Vec<PandaSigningKey>> {
    let mut keys = in_use().await?;
    if keys.is_empty() {
        keys = match first_pair().await {
            // Asked for the first time twice at once: the other pair is there by now.
            Err(error) if db::is_unique_violation(&error) => in_use().await?,
            made => made?,
        };
    }
    keys.sort_by_key(|key| key.role != Some(KeyRole::Active));

    Ok(keys)
}

async fn in_use() -> laravel::Result<Vec<PandaSigningKey>> {
    PandaSigningKey::query()
        .filter(PandaSigningKey::role.is_not_null())
        .get()
        .await
}

async fn first_pair() -> laravel::Result<Vec<PandaSigningKey>> {
    let (active, standby) = (jws::generate_key().await?, jws::generate_key().await?);

    db::transaction(async |_| {
        Ok(vec![
            store(&active, KeyRole::Active).await?,
            store(&standby, KeyRole::Standby).await?,
        ])
    })
    .await
}

pub async fn sign(claims: &Value) -> laravel::Result<String> {
    let keys = keys().await?;
    let active = &keys[0];

    jws::sign(&active.private_key, &active.kid, PERMIT, claims)
}

/// Signs with the standby from now on and makes a new standby, returning the key now active. The
/// new standby is only of use once a release of the package carries it.
pub async fn rotate() -> laravel::Result<PandaSigningKey> {
    let current = keys().await?;
    let next = jws::generate_key().await?;

    db::transaction(async |_| {
        for mut key in current.clone() {
            update!(key { role: None }).await?;
        }
        let mut active = current[1].clone();
        update!(active {
            role: Some(KeyRole::Active)
        })
        .await?;
        store(&next, KeyRole::Standby).await?;

        Ok(active)
    })
    .await
}

async fn store(private_key: &str, role: KeyRole) -> laravel::Result<PandaSigningKey> {
    create!(PandaSigningKey {
        kid: str::random(24),
        private_key: private_key.to_owned(),
        role: Some(role),
    })
    .await
}
