//! Checks on the live server: that every runtime role can reach its own tenant's part and what
//! the platform shares with it, and no more, and how many connections it has to give.

use std::collections::BTreeMap;

use laravel::db::AnyConnection;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::prelude::*;
use url::Url;

use crate::models::{Tenant, TenantDatabaseRole};
use crate::tenancy;
use crate::tenancy::provisioner::{CORE_READERS, SHARED_TABLES};

#[derive(Default)]
pub struct Report {
    /// Isolation that is broken now.
    pub violations: Vec<String>,
    /// Databases outside this platform that tenant roles could open.
    pub warnings: Vec<String>,
}

pub struct Connections {
    /// The server's `max_connections`.
    pub max: i64,
    /// Those of them kept for superusers and reserved roles.
    pub reserved: i64,
    pub used: i64,
    /// Open now, by database.
    pub by_database: BTreeMap<String, i64>,
}

pub async fn connections() -> laravel::Result<Connections> {
    let server = tenancy::admin(None)?;
    let max = scalar(&server, "SELECT current_setting('max_connections')::bigint".to_owned()).await?;
    let reserved = scalar(
        &server,
        "SELECT current_setting('superuser_reserved_connections')::bigint
             + coalesce(current_setting('reserved_connections', true)::bigint, 0)"
            .to_owned(),
    )
    .await?;
    let by_database: Option<String> = server
        .query(
            "SELECT coalesce(json_object_agg(datname, open), '{}')::text FROM (
                 SELECT datname, count(*) AS open FROM pg_stat_activity
                 WHERE datname IS NOT NULL AND backend_type = 'client backend' GROUP BY datname
             ) AS databases",
        )
        .scalar()
        .await?;
    let by_database: BTreeMap<String, i64> = serde_json::from_str(by_database.as_deref().unwrap_or("{}"))?;

    Ok(Connections {
        max,
        reserved,
        used: by_database.values().sum(),
        by_database,
    })
}

pub async fn privileges() -> laravel::Result<Report> {
    let server = tenancy::admin(None)?;
    let tenants = Tenant::query()
        .filter(Tenant::database_name.is_not_null())
        .order_by(Tenant::id.asc())
        .get()
        .await?;
    let central = central_database()?;
    let mut ours: Vec<String> = tenants
        .iter()
        .filter_map(|tenant| tenant.database_name.clone())
        .collect();
    ours.push(central.clone());

    let mut report = Report::default();
    let open_to_all = names(
        &server,
        "SELECT coalesce(json_agg(datname), '[]')::text FROM pg_database, aclexplode(coalesce(datacl, acldefault('d', datdba))) AS acl
         WHERE acl.grantee = 0 AND acl.privilege_type = 'CONNECT' AND datallowconn",
    )
    .await?;
    for database in open_to_all.into_iter().filter(|database| !ours.contains(database)) {
        report
            .warnings
            .push(format!("setiap role bisa membuka database `{database}`"));
    }

    for tenant in &tenants {
        let roles = TenantDatabaseRole::query()
            .filter(TenantDatabaseRole::tenant_id.eq(tenant.id))
            .get()
            .await?;
        for role in roles {
            check_role(&server, tenant, &role, &ours, &central, &mut report.violations).await?;
        }
    }

    Ok(report)
}

async fn check_role(
    server: &AnyConnection,
    tenant: &Tenant,
    role: &TenantDatabaseRole,
    ours: &[String],
    central: &str,
    violations: &mut Vec<String>,
) -> laravel::Result<()> {
    let username = tenancy::identifier(role.username.clone())?;
    let schema = tenancy::identifier(role.capability.clone())?;
    let database = tenancy::database_of(tenant)?;
    let mut violate = |what: String| violations.push(format!("{} ({}): {what}", tenant.slug, role.capability));

    let administrative = scalar(
        server,
        format!(
            "SELECT count(*) FROM pg_roles WHERE rolname = '{username}'
             AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls)"
        ),
    )
    .await?;
    if administrative > 0 {
        violate("punya hak administratif".to_owned());
    }
    let memberships = scalar(
        server,
        format!("SELECT count(*) FROM pg_auth_members WHERE member = '{username}'::regrole"),
    )
    .await?;
    if memberships > 0 {
        violate("menjadi anggota role lain".to_owned());
    }

    for other in ours.iter().filter(|other| **other != database) {
        let query = "SELECT count(*) WHERE has_database_privilege($1::name, $2::name, 'CONNECT')";
        let allowed: Option<i64> = server
            .query(query)
            .bind(username.clone())
            .bind(other.clone())
            .scalar()
            .await?;
        if allowed.unwrap_or_default() > 0 {
            violate(format!("boleh CONNECT ke `{other}`"));
        }
    }

    let login = scalar(
        server,
        format!("SELECT count(*) FROM pg_roles WHERE rolname = '{username}' AND rolcanlogin"),
    )
    .await?;
    if login == 0 {
        // Closed, for a suspended tenant or a disabled application.
        return Ok(());
    }

    // Real sign-ins: its own database must open, the account database must not.
    let own = tenancy::unpooled(tenant, &role.capability).await?;
    if own.query("SELECT 1").unprepared().await.is_err() {
        violate("tidak bisa masuk ke databasenya sendiri".to_owned());

        return Ok(());
    }
    let central_connection = tenancy::unpooled_to(tenant, &role.capability, central).await?;
    if central_connection.query("SELECT 1").unprepared().await.is_ok() {
        violate("bisa masuk ke database pusat".to_owned());
    }

    let reachable = names(
        &own,
        "SELECT coalesce(json_agg(nspname), '[]')::text FROM pg_namespace
         WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
         AND (has_schema_privilege(oid, 'CREATE')
              OR (has_schema_privilege(oid, 'USAGE') AND nspname NOT IN (current_schema(), 'tenancy')))",
    )
    .await?;
    let reads_core = CORE_READERS.contains(&role.capability.as_str());
    for other in reachable {
        // Reading the shared tables takes `USAGE` on their schema. What it opens is checked below.
        if !(reads_core && other == tenancy::CORE) {
            violate(format!("punya hak di skema `{other}`"));
        }
    }
    if reads_core {
        let shared = SHARED_TABLES.map(|table| format!("'{table}'")).join(", ");
        let beyond = scalar(
            &own,
            format!(
                "SELECT count(*) FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
                 WHERE nspname = '{}' AND relkind IN ('r', 'p', 'v', 'm', 'f')
                 AND (has_table_privilege(pg_class.oid, 'INSERT, UPDATE, DELETE, TRUNCATE, REFERENCES, TRIGGER')
                      OR (relname NOT IN ({shared}) AND has_table_privilege(pg_class.oid, 'SELECT')))",
                tenancy::CORE
            ),
        )
        .await?;
        if beyond > 0 {
            violate("punya lebih dari hak baca di skema `core`".to_owned());
        }
    }
    if own
        .query("SELECT current_schema()::text")
        .scalar::<String>()
        .await?
        .as_deref()
        != Some(schema.as_str())
    {
        violate("search_path bukan skemanya".to_owned());
    }

    let writes_identity: Option<i64> = own
        .query(
            "SELECT count(*) WHERE has_table_privilege('tenancy.tenant_identity', 'INSERT, UPDATE, DELETE, TRUNCATE')",
        )
        .scalar()
        .await?;
    if writes_identity.unwrap_or_default() > 0 {
        violate("bisa mengubah penanda identitas".to_owned());
    }
    let marked: Option<String> = own
        .query("SELECT tenant_id::text FROM tenancy.tenant_identity")
        .scalar()
        .await?;
    if marked != Some(tenant.public_id.to_string()) {
        violate("penanda identitas database tidak cocok".to_owned());
    }

    let definer: Option<i64> = own
        .query(
            "SELECT count(*) FROM pg_proc JOIN pg_namespace ON pg_namespace.oid = pronamespace
             WHERE prosecdef AND nspname NOT IN ('pg_catalog', 'information_schema')
             AND has_function_privilege(pg_proc.oid, 'EXECUTE')",
        )
        .scalar()
        .await?;
    if definer.unwrap_or_default() > 0 {
        violate("bisa menjalankan fungsi SECURITY DEFINER".to_owned());
    }

    Ok(())
}

pub(crate) fn central_database() -> laravel::Result<String> {
    let url = tenancy::settings().database_url.or_abort(500)?;

    Ok(Url::parse(&url)?.path().trim_start_matches('/').to_owned())
}

/// A list of names, gathered by the query into one JSON array.
async fn names(connection: &AnyConnection, query: &'static str) -> laravel::Result<Vec<String>> {
    let list: Option<String> = connection.query(query).scalar().await?;

    Ok(match list {
        Some(list) => serde_json::from_str(&list)?,
        None => Vec::new(),
    })
}

async fn scalar(connection: &AnyConnection, query: String) -> laravel::Result<i64> {
    let count: Option<i64> = connection.query(AssertSqlSafe(query)).scalar().await?;

    Ok(count.unwrap_or_default())
}
