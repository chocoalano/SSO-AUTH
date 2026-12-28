use laravel::db::col;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::{account_lifecycle, accounts};
use crate::http::handlers::superadmin::{Justification, event_rows, protect, shell, tally};
use crate::models::{AuditEvent, Membership, MembershipStatus, OauthToken, Passkey, SocialAccount, User};

#[laravel::query]
pub struct Listing {
    q: Option<String>,
    status: Option<String>,
}

pub async fn index(
    Authenticated(admin): Authenticated<User>,
    session: Session,
    Query(listing): Query<Listing>,
) -> laravel::Result<Page> {
    let term = listing.q.as_deref().filter(|term| !term.is_empty());
    let mut query = User::query().filter(term.map(|term| User::name.contains(term) | User::email.contains(term)));
    query = match listing.status.as_deref() {
        Some("suspended") => query.filter(User::suspended_at.is_not_null()),
        Some("unverified") => query.filter(User::email_verified_at.is_null()),
        Some("two_factor") => query.filter(User::two_factor_confirmed_at.is_not_null()),
        Some("superadmin") => query.filter(User::superadmin_at.is_not_null()),
        _ => query,
    };
    let page = query.order_by(User::id.desc()).paginate(15).await?.with_query_string();

    let memberships: Vec<Option<u64>> = Membership::query()
        .filter(
            Membership::user_id.is_in(page.items().iter().map(|user| Some(user.id)).collect::<Vec<_>>())
                & Membership::status.eq(MembershipStatus::Active),
        )
        .pluck(Membership::user_id)
        .await?;
    let memberships = tally(memberships.into_iter().flatten());
    let users = page.map(|user| {
        json!({
            "id": user.id,
            "name": user.name,
            "email": user.email,
            "verified": user.email_verified_at.is_some(),
            "twoFactor": user.has_two_factor(),
            "suspended": user.is_suspended(),
            "superadmin": user.is_superadmin(),
            "tenants": memberships.get(&user.id).copied().unwrap_or_default(),
            "createdAt": user.created_at,
        })
    });

    let counts = json!({
        "all": User::query().count().await?,
        "suspended": User::query().filter(User::suspended_at.is_not_null()).count().await?,
        "unverified": User::query().filter(User::email_verified_at.is_null()).count().await?,
        "twoFactor": User::query().filter(User::two_factor_confirmed_at.is_not_null()).count().await?,
        "superadmin": User::query().filter(User::superadmin_at.is_not_null()).count().await?,
        "newThisWeek": User::query().filter(User::created_at.gt(laravel::now().minus(7_i64.days()).timestamp())).count().await?,
    });

    Ok(inertia::render(
        "superadmin/Users",
        props! {
            admin => shell(&admin, &session),
            users => users,
            counts => counts,
            filters => json!({ "q": listing.q, "status": listing.status }),
        },
    ))
}

pub async fn show(Authenticated(admin): Authenticated<User>, session: Session, user: User) -> laravel::Result<Page> {
    let plan = account_lifecycle::deletion_plan(&user).await?;
    let names = |tenants: &[crate::models::Tenant]| -> Vec<String> {
        tenants.iter().map(|tenant| tenant.name.clone()).collect()
    };
    let passkeys: Vec<Value> = Passkey::query()
        .filter(Passkey::user_id.eq(user.id))
        .get()
        .await?
        .into_iter()
        .map(|passkey| {
            json!({ "id": passkey.id, "name": passkey.name, "lastUsedAt": passkey.last_used_at, "createdAt": passkey.created_at })
        })
        .collect();
    let social: Vec<String> = SocialAccount::query()
        .filter(SocialAccount::user_id.eq(user.id))
        .get()
        .await?
        .into_iter()
        .map(|account| account.provider.to_string())
        .collect();
    let activity: Vec<Value> = accounts::security_activity(&user)
        .await?
        .into_iter()
        .map(|event| json!({ "id": event.id, "action": event.action, "ip": event.ip_address, "at": event.created_at }))
        .collect();
    // What operators did to this account.
    let history = AuditEvent::query()
        .filter(col("action").like("admin_user_%") & col("target").eq(&user.email))
        .order_by(AuditEvent::id.desc())
        .limit(10)
        .get()
        .await?;
    let sessions = OauthToken::query()
        .filter(
            OauthToken::user_id.eq(user.id)
                & OauthToken::revoked_at.is_null()
                & OauthToken::refresh_expires_at.gt(laravel::now()),
        )
        .count()
        .await?;

    Ok(inertia::render(
        "superadmin/User",
        props! {
            admin => shell(&admin, &session),
            person => json!({
                "id": user.id,
                "publicId": user.public_id,
                "name": user.name,
                "email": user.email,
                "pendingEmail": user.pending_email,
                "verified": user.email_verified_at.is_some(),
                "twoFactor": user.has_two_factor(),
                "suspendedAt": user.suspended_at,
                "superadmin": user.is_superadmin(),
                "hasPassword": user.password.is_some(),
                "createdAt": user.created_at,
            }),
            stats => json!({ "sessions": sessions, "failedAttempts": accounts::failed_attempts(&user).await? }),
            organizations => accounts::organizations(&user).await?,
            applications => accounts::connected_applications(&user).await?,
            passkeys => passkeys,
            social => social,
            activity => activity,
            history => event_rows(&history).await?,
            deletion => json!({ "blockedBy": names(&plan.blocked_by), "closing": names(&plan.closing) }),
        },
    ))
}

pub async fn destroy(
    Authenticated(admin): Authenticated<User>,
    user: User,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    protect(&user)?;
    let blocked: Vec<String> = account_lifecycle::deletion_plan(&user)
        .await?
        .blocked_by
        .into_iter()
        .map(|tenant| tenant.name)
        .collect();
    if !blocked.is_empty() {
        invalid!(user => format!(
            "Orang ini satu-satunya pemilik {}. Tenant itu perlu pemilik lain dulu.",
            blocked.join(", ")
        ));
    }

    let email = user.email.clone();
    account_lifecycle::delete(user).await?;
    AuditEvent::record_admin(&admin, None, "admin_user_deleted", &email, &why.reason).await?;

    Ok(Redirect::to("/superadmin/users").with("status", format!("Akun {email} dihapus.")))
}
