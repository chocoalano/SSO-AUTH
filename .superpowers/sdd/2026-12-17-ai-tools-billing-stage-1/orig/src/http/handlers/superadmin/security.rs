use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use serde::Serialize;
use serde_json::{Value, json};

use crate::config::security::Security;
use crate::http::handlers::superadmin::{events_per_day, shell};
use crate::models::{Membership, MembershipStatus, Passkey, Role, SigningKey, User};

#[derive(db::FromRow, Serialize)]
pub struct Targeted {
    pub target: String,
    pub count: i64,
}

pub async fn show(Authenticated(admin): Authenticated<User>, session: Session) -> laravel::Result<Page> {
    let keys = SigningKey::query().order_by(SigningKey::id.desc()).get().await?;
    let keys: Vec<Value> = keys
        .iter()
        .enumerate()
        .map(|(index, key)| json!({ "kid": key.kid, "createdAt": key.created_at, "signing": index == 0 }))
        .collect();
    let admins: Vec<Value> = User::query()
        .filter(User::superadmin_at.is_not_null())
        .order_by(User::superadmin_at.asc())
        .get()
        .await?
        .into_iter()
        .map(|user| {
            json!({
                "name": user.name,
                "email": user.email,
                "twoFactor": user.has_two_factor(),
                "since": user.superadmin_at,
                "you": user.id == admin.id,
            })
        })
        .collect();

    // Tenant owners and admins without a second step: the accounts worth stealing.
    let managers: Vec<Option<u64>> = Membership::query()
        .filter(
            Membership::status.eq(MembershipStatus::Active) & Membership::role.is_in(vec![Role::Owner, Role::Admin]),
        )
        .pluck(Membership::user_id)
        .await?;
    let unprotected = User::query()
        .filter(User::id.is_in(managers.into_iter().flatten().collect::<Vec<_>>()))
        .filter(User::two_factor_confirmed_at.is_null())
        .count()
        .await?;
    let mut passkey_owners: Vec<u64> = Passkey::query().pluck(Passkey::user_id).await?;
    passkey_owners.sort_unstable();
    passkey_owners.dedup();

    let since = (laravel::now().minus(14_i64.days())).timestamp();
    let targeted: Vec<Targeted> = db::table("audit_events")
        .select((col("target"), col("*").count().alias("count")))
        .filter(
            col("action").eq("login_failed")
                & col("target").is_not_null()
                & col("created_at").ge((laravel::now().minus(7_i64.days())).timestamp()),
        )
        .group_by(["target"])
        .order_by(db::raw!("count(*)").desc())
        .limit(5)
        .get::<Targeted>()
        .await?;

    Ok(inertia::render(
        "superadmin/Security",
        props! {
            admin => shell(&admin, &session),
            keys => keys,
            admins => admins,
            posture => json!({
                "users": User::query().count().await?,
                "twoFactor": User::query().filter(User::two_factor_confirmed_at.is_not_null()).count().await?,
                "passkeys": passkey_owners.len(),
                "unprotectedManagers": unprotected,
                "requiredForAdmins": laravel::config().section::<Security>().mfa_required_for_admins,
            }),
            failedLogins => events_per_day("login_failed", since).await?,
            targeted => targeted,
        },
    ))
}
