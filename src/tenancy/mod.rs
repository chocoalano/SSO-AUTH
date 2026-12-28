//! Each tenant has its own database, with a separate role for every part of it.
//!
//! Names are built only from the configured prefix, the tenant's id and catalog codes, which is why
//! they can be written into statements that don't accept parameters.

pub mod audit;
pub mod backup;
pub mod credentials;
pub mod migrator;
pub mod provisioner;

use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::db::AnyConnection;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::prelude::*;
use url::Url;

use crate::actions::oauth::fingerprint;
use crate::config::tenancy::Tenancy;
use crate::models::{Tenant, TenantDatabaseRole, TenantStatus};

/// The part of a tenant's database holding what every application shares.
pub const CORE: &str = "core";
/// Owns the tenant's database and schemas. It can't sign in; migrations assume it.
const OWNER: &str = "owner";

#[derive(Debug, thiserror::Error)]
pub enum TenancyError {
    #[error("`{0}` isn't a valid database or role name")]
    InvalidName(String),
    #[error("set TENANCY_ADMIN_URL to a user that can create databases")]
    NoProvisioner,
    #[error("this tenant has no database for `{0}`")]
    NotProvisioned(String),
    #[error("set TENANCY_SHARED_PASSWORD to 24 or more letters, digits, `-` or `_`")]
    WeakSharedPassword,
    #[error("every role can still open `{0}`; as its owner, revoke CONNECT and TEMPORARY on it from PUBLIC")]
    CentralOpen(String),
    #[error("database `{0}` is marked as another tenant's")]
    IdentityMismatch(String),
    #[error("database `{0}` holds tables but doesn't say whose it is; check it, then run `tenants:adopt`")]
    Unmarked(String),
}

fn settings() -> Tenancy {
    laravel::config().section::<Tenancy>().clone()
}

fn hex(tenant: &Tenant) -> String {
    tenant.public_id.to_string().replace('-', "")
}

fn identifier(name: String) -> Result<String, TenancyError> {
    let valid = name.len() <= 63
        && name
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_'));

    if valid {
        Ok(name)
    } else {
        Err(TenancyError::InvalidName(name))
    }
}

fn new_database_name(tenant: &Tenant) -> Result<String, TenancyError> {
    identifier(format!("{}_tenant_{}", settings().prefix, hex(tenant)))
}

fn role_name(tenant: &Tenant, capability: &str) -> Result<String, TenancyError> {
    identifier(format!("{}_t{}_{capability}", settings().prefix, hex(tenant)))
}

fn database_of(tenant: &Tenant) -> Result<String, TenancyError> {
    let database = tenant
        .database_name
        .clone()
        .ok_or_else(|| TenancyError::NotProvisioned(CORE.to_owned()))?;

    identifier(database)
}

fn admin_url(database: Option<&str>) -> laravel::Result<Url> {
    let settings = settings();
    let production = laravel::config().app.env.is_production();
    let url = settings
        .admin_url
        .or_else(|| settings.database_url.filter(|_| !production))
        .ok_or(TenancyError::NoProvisioner)?;
    let mut url = Url::parse(&url)?;

    if let Some(database) = database {
        url.set_path(database);
    }

    Ok(url)
}

/// A provisioner's connection that builds one schema of a tenant's database as that schema's owner.
/// A migration waiting on a busy table gives up and is retried, rather than queueing every query
/// behind it.
pub fn schema_owner(database: &str, owner: &str, schema: &str) -> laravel::Result<AnyConnection> {
    let session = format!(r#"SET ROLE "{owner}"; SET search_path TO "{schema}"; SET lock_timeout TO '10s'"#);
    let config = ConnectionConfig::new(admin_url(Some(database))?.as_str())
        .max_connections(1)
        .initialize(AssertSqlSafe(session));

    db::manager().connect(config)
}

/// A connection as the provisioner, to the server or to one database on it.
pub fn admin(database: Option<&str>) -> laravel::Result<AnyConnection> {
    db::manager().connect(ConnectionConfig::new(admin_url(database)?.as_str()).max_connections(1))
}

async fn profile(tenant: &Tenant, capability: &str) -> laravel::Result<TenantDatabaseRole> {
    let query = TenantDatabaseRole::tenant_id.eq(tenant.id) & TenantDatabaseRole::capability.eq(capability);

    Ok(TenantDatabaseRole::first_where(query)
        .await?
        .ok_or_else(|| TenancyError::NotProvisioned(capability.to_owned()))?)
}

fn role_url(database: &str, profile: &TenantDatabaseRole) -> laravel::Result<String> {
    let mut url = admin_url(Some(database))?;
    let password = credentials::runtime_password()?;
    url.set_username(&profile.username)
        .and_then(|()| url.set_password(Some(&password)))
        .map_err(|()| TenancyError::NoProvisioner)?;

    Ok(url.into())
}

/// Connections one process of the platform may hold to one part of a tenant's database.
pub const POOL: u32 = 2;

/// The named connection to part of an active tenant's database, registering it on first use.
///
/// Reads the registry from the default connection, so call it outside any tenant's scope.
pub async fn connection(tenant: &Tenant, capability: &str) -> laravel::Result<String> {
    laravel::abort_if(tenant.status != TenantStatus::Active, 503)?;
    let profile = profile(tenant, capability).await?;
    // A new password gets a new name, so a pool holding the old one is never reused.
    let password = credentials::runtime_password()?;
    let name = format!(
        "{}:{}:{}",
        profile.username,
        profile.credential_version,
        fingerprint(&password)
    );
    let manager = db::manager();

    if !manager.connection_names().contains(&name) {
        let config = ConnectionConfig::new(role_url(&database_of(tenant)?, &profile)?)
            .max_connections(POOL)
            .idle_timeout(60.seconds())
            .acquire_timeout(5.seconds());
        manager.add_connection(name.clone(), config);
    }

    Ok(name)
}

/// A connection of its own as one of the tenant's roles, for health checks.
pub async fn unpooled(tenant: &Tenant, capability: &str) -> laravel::Result<AnyConnection> {
    unpooled_to(tenant, capability, &database_of(tenant)?).await
}

/// Signs in as the tenant's role to a database of the caller's choosing, which isolation checks use.
pub async fn unpooled_to(tenant: &Tenant, capability: &str, database: &str) -> laravel::Result<AnyConnection> {
    let profile = profile(tenant, capability).await?;
    let config = ConnectionConfig::new(role_url(database, &profile)?)
        .max_connections(1)
        .acquire_timeout(5.seconds());

    db::manager().connect(config)
}

/// Runs `work` with the tenant's shared records as the database every query goes to.
///
/// It takes a closure because a query is tied to a connection when it's built, not when it runs:
/// one built before this call would silently read the central database.
pub async fn on_core<T>(tenant: &Tenant, work: impl AsyncFnOnce() -> laravel::Result<T>) -> laravel::Result<T> {
    let connection = connection(tenant, CORE).await?;

    db::using_connection(connection, async { work().await }).await
}
