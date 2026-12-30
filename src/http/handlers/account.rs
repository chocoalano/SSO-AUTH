use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::{
    account_lifecycle, accounts, applications, panda_licenses, panda_orders, social, tenants as tenant_actions,
    two_factor,
};
use crate::http::handlers::tenants;
use crate::http::middleware::can_encrypt_history;
use crate::jobs::Notice;
use crate::models::{Membership, MembershipStatus, Passkey, Standing, Tenant, TenantStatus, User};
use crate::social::{self as providers, Choice};
use crate::support::totp;

#[laravel::input(fills = User)]
#[validate(authenticated)]
pub struct Profile {
    #[validate(required, max_length(255))]
    name: String,
}

#[derive(Serialize)]
struct Connection {
    #[serde(flatten)]
    choice: Choice,
    connected: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TwoFactor {
    enabled: bool,
    /// They manage a tenant, the platform requires it of them, and it is off.
    required: bool,
    /// Present while setup waits for its first code.
    setup: Option<Setup>,
    /// Present only on the visit right after they were made.
    recovery_codes: Option<Vec<String>>,
    recovery_codes_left: usize,
}

#[derive(Serialize)]
struct Setup {
    uri: String,
    secret: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Deletion {
    blocked_by: Vec<String>,
    closing: Vec<String>,
    /// How many running Panda Panel licenses nobody will manage any more.
    licenses: usize,
    /// Whether they bought any, which stays on record.
    purchases: bool,
}

#[derive(Serialize)]
struct Activity {
    id: u64,
    action: String,
    ip: Option<String>,
    at: Timestamp,
}

pub async fn show(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Page> {
    let mut connections = Vec::new();
    for choice in providers::choices() {
        let connected = social::connected(&user, choice.key).await?.is_some();
        connections.push(Connection { choice, connected });
    }

    let setup = user
        .two_factor_secret
        .as_ref()
        .filter(|_| !user.has_two_factor())
        .map(|secret| Setup {
            uri: totp::uri(secret, &user.email, &laravel::config().app.name),
            secret: secret.to_string(),
        });
    let two_factor = TwoFactor {
        enabled: user.has_two_factor(),
        required: two_factor::is_owed_by(&user).await?,
        setup,
        recovery_codes: session.get("recovery_codes"),
        recovery_codes_left: user.two_factor_recovery_codes.as_ref().map_or(0, |codes| codes.len()),
    };
    let activity: Vec<Activity> = accounts::security_activity(&user)
        .await?
        .into_iter()
        .map(|event| Activity {
            id: event.id,
            action: event.action,
            ip: event.ip_address,
            at: event.created_at,
        })
        .collect();

    let plan = account_lifecycle::deletion_plan(&user).await?;
    let names = |tenants: Vec<Tenant>| tenants.into_iter().map(|tenant| tenant.name).collect();
    let deletion = Deletion {
        blocked_by: names(plan.blocked_by),
        closing: names(plan.closing),
        licenses: panda_licenses::owned_by(&user)
            .await?
            .iter()
            .filter(|license| license.standing() == Standing::Active)
            .count(),
        purchases: panda_orders::has_paid(&user).await?,
    };

    // The page can carry secrets, so the browser must not keep it readable in its history.
    Ok(inertia::render(
        "Account",
        props! {
            console => tenants::shell(&user, None).await?,
            hasPassword => user.password.is_some(),
            emailVerified => user.email_verified_at.is_some(),
            connections => connections,
            twoFactor => two_factor,
            applications => accounts::connected_applications(&user).await?,
            workspaces => workspaces(&user).await?,
            organizations => accounts::organizations(&user).await?,
            activity => activity,
            failedAttempts => accounts::failed_attempts(&user).await?,
            passwordChangedAt => accounts::password_changed_at(&user).await?,
            pendingEmail => &user.pending_email,
            passkeys => Passkey::query().filter(Passkey::user_id.eq(user.id)).order_by(Passkey::id.asc()).get().await?,
            deletion => deletion,
            user => user,
        },
    )
    .encrypt_history(can_encrypt_history()))
}

/// What this person may open, organization by organization, signed in to it before or not.
async fn workspaces(user: &User) -> laravel::Result<Vec<Value>> {
    let memberships = Membership::query()
        .with(Membership::tenant)
        .filter(Membership::user_id.eq(user.id) & Membership::status.eq(MembershipStatus::Active))
        .order_by(Membership::id.asc())
        .get()
        .await?;
    let mut workspaces = Vec::new();

    for membership in memberships {
        if membership.tenant.status != TenantStatus::Active {
            continue;
        }
        let apps = tenant_actions::launcher(&membership.tenant, user).await?;
        if !apps.is_empty() {
            workspaces.push(json!({ "name": membership.tenant.name, "apps": apps }));
        }
    }

    Ok(workspaces)
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(profile): Valid<Profile>,
) -> laravel::Result<Redirect> {
    let is_renamed = profile.name != user.name;
    update!(user { ..profile }).await?;

    if is_renamed {
        let changed = vec!["name".to_owned()];
        applications::tell_connected(&user, Notice::Updated { changed }).await?;
    }

    Ok(Redirect::back().with("status", "Profil disimpan."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Closure {
    #[validate(required.message(":Attribute wajib diisi."), label = "password sekarang")]
    current_password: Password,
}

pub async fn destroy(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<Closure>,
) -> laravel::Result<Redirect> {
    accounts::confirm_password(&auth, &user, &form.current_password).await?;
    account_lifecycle::delete(user).await?;
    auth.logout().await?;
    inertia::clear_history()?;

    Ok(Redirect::to("/login").with("status", "Akun Anda sudah dihapus."))
}
