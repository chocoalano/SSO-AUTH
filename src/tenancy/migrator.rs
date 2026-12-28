//! Migrations of tenant databases, run by the framework's migrator. Each schema keeps its own
//! `migrations` table, which the schema's runtime role may only read.

use std::collections::BTreeMap;

use laravel::db::{self, Migrations};
use laravel_database::db::migrations::{Migrator, Ran};

use crate::models::Tenant;
use crate::tenancy::{self, CORE, OWNER};

/// The migrations of each schema of a tenant's database, by capability code. An application's are
/// compiled in from its project, so adding one means building the platform again.
pub struct TenantMigrations(BTreeMap<&'static str, Migrations>);

impl TenantMigrations {
    pub fn bundled() -> Self {
        Self(BTreeMap::new())
            .with(CORE, db::migrations!("database/tenant/core"))
            .with("hrms", db::migrations!("../HRMS/database/tenant"))
    }

    pub fn with(mut self, capability: &'static str, migrations: Migrations) -> Self {
        self.0.insert(capability, migrations);
        self
    }

    pub fn of(&self, capability: &str) -> Option<&Migrations> {
        self.0.get(capability)
    }
}

/// Applies whatever hasn't run yet in one schema of the tenant's database, as the schema's owner.
/// The caller holds the tenant's provisioning lock.
pub async fn run(tenant: &Tenant, capability: &str, migrations: &Migrations) -> laravel::Result<()> {
    let database = tenancy::database_of(tenant)?;
    let owner = tenancy::role_name(tenant, OWNER)?;
    let schema = tenancy::identifier(capability.to_owned())?;
    let connection = tenancy::schema_owner(&database, &owner, &schema)?;

    Migrator { connection, migrations }.migrate(|_| {}).await?;

    Ok(())
}

/// What one schema of a tenant's database has run, oldest first, and what the platform still has
/// for it.
pub struct Status {
    pub ran: Vec<Ran>,
    pub pending: Vec<&'static str>,
}

/// Reads the schema's `migrations` table and changes nothing.
pub async fn status(tenant: &Tenant, capability: &str, migrations: &Migrations) -> laravel::Result<Status> {
    let database = tenancy::database_of(tenant)?;
    let owner = tenancy::role_name(tenant, OWNER)?;
    let schema = tenancy::identifier(capability.to_owned())?;
    let connection = tenancy::schema_owner(&database, &owner, &schema)?;
    let ran = Migrator { connection, migrations }.ran().await?;
    let pending = migrations
        .by_name()
        .into_keys()
        .filter(|name| !ran.iter().any(|done| done.name == *name))
        .collect();

    Ok(Status { ran, pending })
}
