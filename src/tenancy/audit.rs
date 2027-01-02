//! Checks on the live server: that every runtime role can reach its own tenant's part and what
//! the platform shares with it, and no more, and how many connections it has to give.

use std::collections::BTreeMap;

use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, AnyConnection};
use laravel::prelude::*;
use url::Url;

use crate::models::{Tenant, TenantDatabaseRole, TenantStatus};
use crate::tenancy;
use crate::tenancy::provisioner::{CORE_READERS, SHARED_TABLES};
use crate::tenancy::support::classification::{WRITABLE, open_columns, registry};

/// The triggers that keep each log of the platform append-only, by table. They are what the tables'
/// promise; a role that owns a table can switch them off without any privilege looking different.
const PLATFORM_LOGS: [(&str, &[&str]); 6] = [
    (
        "support_sessions",
        &[
            "support_sessions_no_delete",
            "support_sessions_no_truncate",
            "support_sessions_close_once",
        ],
    ),
    (
        "support_statements",
        &[
            "support_statements_no_delete",
            "support_statements_no_truncate",
            "support_statements_finish_once",
        ],
    ),
    (
        "support_events",
        &["support_events_append_only", "support_events_no_truncate"],
    ),
    (
        "support_change_requests",
        &[
            "support_changes_start_as_proposals",
            "support_changes_move_forward",
            "support_changes_no_delete",
            "support_changes_no_truncate",
        ],
    ),
    (
        "support_operations",
        &[
            "support_operations_start_as_orders",
            "support_operations_finish_once",
            "support_operations_no_delete",
            "support_operations_no_truncate",
        ],
    ),
    (
        "support_operation_approvals",
        &[
            "support_approvals_start_pending",
            "support_approvals_move_forward",
            "support_approvals_no_delete",
            "support_approvals_no_truncate",
        ],
    ),
];

/// The same in a tenant's database: the record of support access the platform keeps there, and the
/// audit tables of HRMS, which support staff must never be able to rewrite. The schema of an
/// application that is not installed, or has not made its audit tables yet, has nothing to check.
const TENANT_LOGS: [(&str, &str, &[&str], bool); 4] = [
    (
        "core",
        "support_events",
        &["support_events_append_only", "support_events_no_truncate"],
        true,
    ),
    (
        "hrms",
        "audit_events",
        &["audit_events_append_only", "audit_events_no_truncate"],
        false,
    ),
    (
        "hrms",
        "audit_corrections",
        &["audit_corrections_append_only", "audit_corrections_no_truncate"],
        false,
    ),
    (
        "hrms",
        "audit_legal_holds",
        &[
            "audit_legal_holds_no_delete",
            "audit_legal_holds_no_truncate",
            "audit_legal_holds_release_only",
        ],
        false,
    ),
];

#[derive(Default)]
pub struct Report {
    /// Isolation that is broken now.
    pub violations: Vec<String>,
    /// Databases outside this platform that tenant roles could open.
    pub warnings: Vec<String>,
    /// Logins that may do what no runtime role may, and what keeps them to it.
    pub exceptions: Vec<String>,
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
    for database in open_to_all.iter().filter(|database| !ours.contains(database)) {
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

    for tenant in &tenants {
        check_support_roles(&server, tenant, &mut report.violations).await?;
    }
    check_logins(&server, &tenants, &open_to_all, &mut report).await?;

    check_platform_logs(&mut report.violations).await?;
    for tenant in &tenants {
        check_tenant_logs(tenant, &mut report.violations).await?;
    }

    Ok(report)
}

/// The triggers of the platform's logs, on the database the application itself uses.
async fn check_platform_logs(violations: &mut Vec<String>) -> laravel::Result<()> {
    let found: Option<String> = db::query!(
        "SELECT coalesce(json_agg(nspname || '.' || relname || '.' || tgname || ':' || tgenabled::text), '[]')::text
         FROM pg_trigger JOIN pg_class ON pg_class.oid = tgrelid JOIN pg_namespace ON pg_namespace.oid = relnamespace
         WHERE NOT tgisinternal AND pg_table_is_visible(pg_class.oid) AND relname LIKE 'support\\_%'"
    )
    .scalar()
    .await?;
    let tables: Option<String> = db::query!(
        "SELECT coalesce(json_agg(nspname || '.' || relname), '[]')::text
         FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
         WHERE relkind = 'r' AND pg_table_is_visible(pg_class.oid) AND relname LIKE 'support\\_%'"
    )
    .scalar()
    .await?;
    let tables: Vec<String> = serde_json::from_str(tables.as_deref().unwrap_or("[]"))?;
    let found: Vec<String> = serde_json::from_str(found.as_deref().unwrap_or("[]"))?;
    let schema = db::query!("SELECT current_schema()::text")
        .scalar::<String>()
        .await?
        .unwrap_or_default();

    let wanted = PLATFORM_LOGS
        .iter()
        .map(|(table, triggers)| (schema.as_str(), *table, *triggers, true));
    check_triggers("platform", wanted, &tables, &found, violations);

    Ok(())
}

/// The triggers of the logs in one tenant's database.
async fn check_tenant_logs(tenant: &Tenant, violations: &mut Vec<String>) -> laravel::Result<()> {
    let database = tenancy::database_of(tenant)?;
    let inside = tenancy::admin(Some(&database))?;
    let found = names_of(
        &inside,
        "SELECT coalesce(json_agg(nspname || '.' || relname || '.' || tgname || ':' || tgenabled::text), '[]')::text
         FROM pg_trigger JOIN pg_class ON pg_class.oid = tgrelid JOIN pg_namespace ON pg_namespace.oid = relnamespace
         WHERE NOT tgisinternal AND nspname IN ('core', 'hrms')"
            .to_owned(),
    )
    .await?;
    let tables = names_of(
        &inside,
        "SELECT coalesce(json_agg(nspname || '.' || relname), '[]')::text
         FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
         WHERE relkind = 'r' AND nspname IN ('core', 'hrms')"
            .to_owned(),
    )
    .await?;

    let wanted = TENANT_LOGS.iter().copied();
    check_triggers(&tenant.slug, wanted, &tables, &found, violations);

    Ok(())
}

/// Each named trigger must be there and fire as it should (`O`, the setting a trigger is made with).
/// `found` is `schema.table.trigger:state` of what the database has, `tables` is `schema.table`.
fn check_triggers<'a>(
    whose: &str,
    wanted: impl Iterator<Item = (&'a str, &'a str, &'a [&'a str], bool)>,
    tables: &[String],
    found: &[String],
    violations: &mut Vec<String>,
) {
    for (schema, table, triggers, required) in wanted {
        let relation = format!("{schema}.{table}");
        if !tables.contains(&relation) {
            if required {
                violations.push(format!("{whose}: tabel log `{relation}` tidak ada"));
            }

            continue;
        }

        for trigger in triggers {
            let label = format!("{relation}.{trigger}");
            match found.iter().find_map(|line| line.strip_prefix(&format!("{label}:"))) {
                None => violations.push(format!(
                    "{whose}: pemicu `{label}` hilang, jadi `{relation}` tidak lagi dijaga append-only"
                )),
                Some("O") => {}
                Some("D") => violations.push(format!(
                    "{whose}: pemicu `{label}` dimatikan (tgenabled = D), jadi `{relation}` tidak lagi dijaga append-only"
                )),
                Some(state) => violations.push(format!(
                    "{whose}: pemicu `{label}` diubah sehingga tidak aktif seperti semula (tgenabled = {state}, seharusnya O)"
                )),
            }
        }
    }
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

    let support_log: Option<i64> = own
        .query(
            "SELECT count(*) FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
             WHERE nspname = 'core' AND relname = 'support_events'
             AND has_table_privilege(pg_class.oid, 'SELECT, INSERT, UPDATE, DELETE, TRUNCATE, REFERENCES, TRIGGER')",
        )
        .scalar()
        .await?;
    if support_log.unwrap_or_default() > 0 {
        violate("bisa membaca atau mengubah catatan dukungan".to_owned());
    }

    Ok(())
}

/// The support roles of one tenant: they sign nobody in, own nothing, and may read exactly what
/// the classification names and nothing else, and write nothing.
async fn check_support_roles(
    server: &AnyConnection,
    tenant: &Tenant,
    violations: &mut Vec<String>,
) -> laravel::Result<()> {
    let database = tenancy::database_of(tenant)?;
    let inside = tenancy::admin(Some(&database))?;

    for mode in ["ro", "pii", "rw"] {
        let role = tenancy::role_name(tenant, &format!("support_{mode}"))?;
        if scalar(
            server,
            format!("SELECT count(*) FROM pg_roles WHERE rolname = '{role}'"),
        )
        .await?
            == 0
        {
            continue;
        }
        let mut violate = |what: String| violations.push(format!("{} (dukungan {mode}): {what}", tenant.slug));

        let administrative = scalar(
            server,
            format!(
                "SELECT count(*) FROM pg_roles WHERE rolname = '{role}'
                 AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls OR rolcanlogin)"
            ),
        )
        .await?;
        if administrative > 0 {
            violate("punya hak administratif atau bisa masuk".to_owned());
        }
        let memberships = scalar(
            server,
            format!("SELECT count(*) FROM pg_auth_members WHERE member = '{role}'::regrole"),
        )
        .await?;
        if memberships > 0 {
            violate("menjadi anggota role lain".to_owned());
        }
        let owned = scalar(
            &inside,
            format!(
                "SELECT (SELECT count(*) FROM pg_class WHERE relowner = '{role}'::regrole)
                      + (SELECT count(*) FROM pg_proc WHERE proowner = '{role}'::regrole)
                      + (SELECT count(*) FROM pg_namespace WHERE nspowner = '{role}'::regrole)
                      + (SELECT count(*) FROM pg_database WHERE datdba = '{role}'::regrole)"
            ),
        )
        .await?;
        if owned > 0 {
            violate("memiliki objek".to_owned());
        }
        let in_database = scalar(
            server,
            format!("SELECT count(*) WHERE has_database_privilege('{role}', '{database}', 'CREATE, TEMPORARY')"),
        )
        .await?;
        if in_database > 0 {
            violate("boleh membuat objek di database".to_owned());
        }

        let usable_schemas = names_of(
            &inside,
            format!(
                "SELECT coalesce(json_agg(nspname), '[]')::text FROM pg_namespace
                 WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
                 AND has_schema_privilege('{role}', oid, 'USAGE')"
            ),
        )
        .await?;
        let expected_schemas: &[&str] = &[tenancy::CORE, "hrms"];
        for schema in usable_schemas
            .iter()
            .filter(|schema| !expected_schemas.contains(&schema.as_str()))
        {
            violate(format!("punya hak di skema `{schema}`"));
        }
        let creating = names_of(
            &inside,
            format!(
                "SELECT coalesce(json_agg(nspname), '[]')::text FROM pg_namespace
                 WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
                 AND has_schema_privilege('{role}', oid, 'CREATE')"
            ),
        )
        .await?;
        for schema in creating {
            violate(format!("boleh membuat objek di skema `{schema}`"));
        }

        let readable = names_of(
            &inside,
            format!(
                "SELECT coalesce(json_agg(nspname || '.' || relname || '.' || attname), '[]')::text
                 FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
                 JOIN pg_attribute ON attrelid = pg_class.oid AND attnum > 0 AND NOT attisdropped
                 WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
                 AND relkind IN ('r', 'p', 'v', 'm', 'f')
                 AND CASE WHEN relkind IN ('r', 'p', 'v', 'm', 'f')
                          THEN has_column_privilege('{role}', pg_class.oid, attnum, 'SELECT') ELSE false END"
            ),
        )
        .await?;
        let named = readable_by(mode);
        let beyond: Vec<&String> = readable.iter().filter(|column| !named.contains(*column)).collect();
        if !beyond.is_empty() {
            let shown: Vec<&str> = beyond.iter().take(5).map(|column| column.as_str()).collect();
            violate(format!(
                "bisa membaca {} kolom di luar klasifikasi, misalnya {}",
                beyond.len(),
                shown.join(", ")
            ));
        }

        let (expected_insert, expected_update, expected_delete) = writes_of(mode);
        for (privilege, expected) in [("INSERT", &expected_insert), ("UPDATE", &expected_update)] {
            let granted = names_of(
                &inside,
                format!(
                    "SELECT coalesce(json_agg(nspname || '.' || relname || '.' || attname), '[]')::text
                     FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
                     JOIN pg_attribute ON attrelid = pg_class.oid AND attnum > 0 AND NOT attisdropped
                     WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
                     AND CASE WHEN relkind IN ('r', 'p', 'v', 'm', 'f')
                              THEN has_column_privilege('{role}', pg_class.oid, attnum, '{privilege}') ELSE false END"
                ),
            )
            .await?;
            for column in granted.iter().filter(|column| !expected.contains(*column)) {
                violate(format!("bisa mengubah kolom `{column}` ({privilege})"));
            }
        }
        let deletable = names_of(
            &inside,
            format!(
                "SELECT coalesce(json_agg(nspname || '.' || relname), '[]')::text
                 FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
                 WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
                 AND CASE WHEN relkind IN ('r', 'p', 'v', 'm', 'f')
                          THEN has_table_privilege('{role}', pg_class.oid, 'DELETE') ELSE false END"
            ),
        )
        .await?;
        for relation in deletable.iter().filter(|relation| !expected_delete.contains(*relation)) {
            violate(format!("bisa menghapus baris `{relation}`"));
        }
        let structural = names_of(
            &inside,
            format!(
                "SELECT coalesce(json_agg(nspname || '.' || relname), '[]')::text
                 FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
                 WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
                 AND CASE WHEN relkind IN ('r', 'p', 'v', 'm', 'f')
                          THEN has_any_column_privilege('{role}', pg_class.oid, 'REFERENCES')
                               OR has_table_privilege('{role}', pg_class.oid, 'TRUNCATE, REFERENCES, TRIGGER')
                          ELSE false END"
            ),
        )
        .await?;
        for relation in structural {
            violate(format!(
                "bisa mengosongkan, mengaitkan, atau memasang pemicu pada `{relation}`"
            ));
        }
        let sequences = names_of(
            &inside,
            format!(
                "SELECT coalesce(json_agg(nspname || '.' || relname), '[]')::text
                 FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
                 WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
                 AND CASE WHEN relkind = 'S'
                          THEN has_sequence_privilege('{role}', pg_class.oid, 'USAGE, SELECT, UPDATE') ELSE false END"
            ),
        )
        .await?;
        let mut allowed_sequences = Vec::new();
        let mut tables: Vec<&str> = expected_insert
            .iter()
            .filter_map(|column| column.rsplit_once('.').map(|(table, _)| table))
            .collect();
        tables.dedup();
        for table in tables {
            let name = scalar_text(
                &inside,
                format!(
                    "SELECT CASE WHEN to_regclass('{table}') IS NULL THEN '' ELSE coalesce(pg_get_serial_sequence('{table}', 'id'), '') END"
                ),
            )
            .await?;
            if !name.is_empty() {
                allowed_sequences.push(name);
            }
        }
        for sequence in sequences
            .iter()
            .filter(|sequence| !allowed_sequences.contains(*sequence))
        {
            violate(format!("bisa memakai urutan `{sequence}`"));
        }

        let functions = names_of(
            &inside,
            format!(
                "SELECT coalesce(json_agg(nspname || '.' || proname), '[]')::text
                 FROM pg_proc JOIN pg_namespace ON pg_namespace.oid = pronamespace
                 WHERE nspname NOT IN ('pg_catalog', 'information_schema') AND prosecdef
                 AND has_function_privilege('{role}', pg_proc.oid, 'EXECUTE')"
            ),
        )
        .await?;
        for function in functions {
            if function != "core.record_support_event" {
                violate(format!("bisa menjalankan fungsi SECURITY DEFINER `{function}`"));
            }
        }
    }

    Ok(())
}

/// What a support role may read, by the classification: `schema.table.column`. The write role reads
/// the open columns of the tables it may write, and no others.
fn readable_by(mode: &str) -> Vec<String> {
    if mode == "rw" {
        return WRITABLE
            .iter()
            .flat_map(|spec| {
                open_columns(spec.table)
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |column| format!("hrms.{}.{column}", spec.table))
            })
            .collect();
    }

    registry("hrms")
        .iter()
        .flat_map(|spec| {
            let sensitive: &[&str] = if mode == "pii" { spec.sensitive } else { &[] };
            spec.open
                .iter()
                .chain(sensitive)
                .map(move |column| format!("hrms.{}.{column}", spec.table))
        })
        .collect()
}

/// What a support role may change, by `WRITABLE`: the columns it may insert, the columns it may
/// update (both as `schema.table.column`), and the tables it may delete from. The read roles may
/// change nothing.
fn writes_of(mode: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    if mode != "rw" {
        return Default::default();
    }

    let mut insert = Vec::new();
    let mut update = Vec::new();
    let mut delete = Vec::new();
    for spec in WRITABLE {
        let open = open_columns(spec.table).unwrap_or_default();
        insert.extend(
            spec.insert_columns
                .iter()
                .filter(|column| **column != "id" && open.contains(column))
                .map(|column| format!("hrms.{}.{column}", spec.table)),
        );
        update.extend(
            spec.update_columns
                .iter()
                .filter(|column| open.contains(column))
                .map(|column| format!("hrms.{}.{column}", spec.table)),
        );
        if spec.delete {
            delete.push(format!("hrms.{}", spec.table));
        }
    }

    (insert, update, delete)
}

/// The three support logins are the only ones that may act as the tenants' support roles, so they
/// are the exceptions to a role having no membership. Each acts as the roles of its own mode and
/// no other, since a login with two could raise itself from one to the other in mid-session, and
/// each may hold nothing of its own.
async fn check_logins(
    server: &AnyConnection,
    tenants: &[Tenant],
    open_to_all: &[String],
    report: &mut Report,
) -> laravel::Result<()> {
    check_first_design_login(server, &mut report.violations).await?;

    for mode in tenancy::SUPPORT_MODES {
        let login = tenancy::support_login(mode)?;
        if scalar(
            server,
            format!("SELECT count(*) FROM pg_roles WHERE rolname = '{login}'"),
        )
        .await?
            == 0
        {
            continue;
        }
        report.exceptions.push(format!(
            "`{login}` boleh bertindak sebagai role dukungan `{mode}` semua tenant lewat SET ROLE, dan tidak punya hak sendiri"
        ));
        let mut violations = Vec::new();
        let mut violate = |what: String| violations.push(format!("{login}: {what}"));

        let administrative = scalar(
            server,
            format!(
                "SELECT count(*) FROM pg_roles WHERE rolname = '{login}'
                 AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls)"
            ),
        )
        .await?;
        if administrative > 0 {
            violate("punya hak administratif".to_owned());
        }
        if scalar(
            server,
            format!("SELECT count(*) FROM pg_roles WHERE rolname = '{login}' AND rolinherit"),
        )
        .await?
            > 0
        {
            violate("mewarisi hak role yang menjadi induknya".to_owned());
        }

        let mut own_roles = Vec::new();
        for tenant in tenants {
            own_roles.push(tenancy::role_name(tenant, &format!("support_{mode}"))?);
        }
        let memberships = names_of(
            server,
            format!(
                "SELECT coalesce(json_agg(granted.rolname), '[]')::text
                 FROM pg_auth_members JOIN pg_roles granted ON granted.oid = roleid
                 WHERE member = '{login}'::regrole"
            ),
        )
        .await?;
        for role in memberships.iter().filter(|role| !own_roles.contains(role)) {
            violate(format!(
                "menjadi anggota role `{role}`, yang bukan role dukungan `{mode}`"
            ));
        }

        let connectable = names_of(
            server,
            format!(
                "SELECT coalesce(json_agg(datname), '[]')::text FROM pg_database
                 WHERE datallowconn AND has_database_privilege('{login}', datname, 'CONNECT')"
            ),
        )
        .await?;
        for database in connectable.iter().filter(|database| !open_to_all.contains(database)) {
            match tenants
                .iter()
                .find(|tenant| tenant.database_name.as_deref() == Some(database.as_str()))
            {
                Some(tenant) if tenant.status == TenantStatus::Suspended => {
                    violate(format!("boleh CONNECT ke `{database}`, milik tenant yang ditangguhkan"));
                }
                Some(_) => {}
                None => violate(format!("boleh CONNECT ke `{database}`")),
            }
        }

        for tenant in tenants {
            let database = tenancy::database_of(tenant)?;
            let inside = tenancy::admin(Some(&database))?;
            let own = scalar(
                server,
                format!("SELECT count(*) WHERE has_database_privilege('{login}', '{database}', 'CREATE, TEMPORARY')"),
            )
            .await?;
            let held = names_of(
                &inside,
                format!(
                    "SELECT coalesce(json_agg(what), '[]')::text FROM (
                         SELECT 'skema ' || nspname AS what FROM pg_namespace
                         WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
                         AND has_schema_privilege('{login}', oid, 'USAGE, CREATE')
                         UNION ALL
                         SELECT nspname || '.' || relname FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
                         WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema'
                         AND CASE WHEN relkind IN ('r', 'p', 'v', 'm', 'f', 'S')
                                  THEN has_table_privilege('{login}', pg_class.oid, 'SELECT, INSERT, UPDATE, DELETE, TRUNCATE, REFERENCES, TRIGGER')
                                       OR (relkind <> 'S' AND has_any_column_privilege('{login}', pg_class.oid, 'SELECT, INSERT, UPDATE, REFERENCES'))
                                  ELSE false END
                         UNION ALL
                         SELECT 'fungsi ' || nspname || '.' || proname FROM pg_proc JOIN pg_namespace ON pg_namespace.oid = pronamespace
                         WHERE nspname NOT IN ('pg_catalog', 'information_schema') AND prosecdef
                         AND has_function_privilege('{login}', pg_proc.oid, 'EXECUTE')
                     ) AS held"
                ),
            )
            .await?;
            if own > 0 {
                violate(format!("boleh membuat objek di `{database}`"));
            }
            for what in held {
                violate(format!("punya hak sendiri di `{database}`: {what}"));
            }
        }
        report.violations.extend(violations);
    }

    Ok(())
}

/// What the first design made, one login for every mode, may stay as a role but may not sign in or
/// act as anything; `tenants:support-provision` takes it apart.
async fn check_first_design_login(server: &AnyConnection, violations: &mut Vec<String>) -> laravel::Result<()> {
    let legacy = tenancy::legacy_support_executor()?;
    let left = scalar(
        server,
        format!(
            "SELECT (SELECT count(*) FROM pg_roles WHERE rolname = '{legacy}' AND rolcanlogin)
                  + (SELECT count(*) FROM pg_auth_members WHERE member = to_regrole('{legacy}'))"
        ),
    )
    .await?;
    if left > 0 {
        violations.push(format!(
            "{legacy}: login tunggal rancangan lama masih bisa masuk atau bertindak sebagai role; jalankan tenants:support-provision"
        ));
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

/// A list of names, gathered by a query this module wrote from validated names.
async fn names_of(connection: &AnyConnection, query: String) -> laravel::Result<Vec<String>> {
    let list: Option<String> = connection.query(AssertSqlSafe(query)).scalar().await?;

    Ok(match list {
        Some(list) => serde_json::from_str(&list)?,
        None => Vec::new(),
    })
}

async fn scalar(connection: &AnyConnection, query: String) -> laravel::Result<i64> {
    let count: Option<i64> = connection.query(AssertSqlSafe(query)).scalar().await?;

    Ok(count.unwrap_or_default())
}

async fn scalar_text(connection: &AnyConnection, query: String) -> laravel::Result<String> {
    let text: Option<String> = connection.query(AssertSqlSafe(query)).scalar().await?;

    Ok(text.unwrap_or_default())
}
