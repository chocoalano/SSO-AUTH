//! Makes the database server and one tenant's database match what support access is allowed to
//! be. Every step converges on the same result however often it runs, and none leaves a privilege
//! behind that the classification no longer names.

use std::collections::BTreeMap;

use laravel::db::AnyConnection;
use laravel::db::sqlx::AssertSqlSafe;

use super::classification::{HIDDEN, TableSpec, WRITABLE, WritableSpec, open_columns, registry};
use crate::models::{Tenant, TenantStatus};
use crate::tenancy::{self, CORE, credentials};

/// The schema whose columns are classified. Others stay closed until they are.
const HRMS: &str = "hrms";
const EVENT_FUNCTION: &str = "core.record_support_event(text, text, text)";
/// What the executor and the support roles are made as: nothing but what they are granted.
const NO_POWERS: &str = "NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS NOINHERIT";
/// What repairing them may say. A provisioner that is not a superuser can't even clear the others.
const STILL_NO_POWERS: &str = "NOCREATEDB NOCREATEROLE NOINHERIT";

struct Roles {
    read: String,
    read_sensitive: String,
    write: String,
}

impl Roles {
    fn of(tenant: &Tenant) -> Result<Self, tenancy::TenancyError> {
        Ok(Self {
            read: tenancy::role_name(tenant, "support_ro")?,
            read_sensitive: tenancy::role_name(tenant, "support_pii")?,
            write: tenancy::role_name(tenant, "support_rw")?,
        })
    }

    fn all(&self) -> [&str; 3] {
        [&self.read, &self.read_sensitive, &self.write]
    }

    /// The one role a login of this mode may act as.
    fn of_mode(&self, mode: &str) -> &str {
        match mode {
            "ro" => &self.read,
            "pii" => &self.read_sensitive,
            _ => &self.write,
        }
    }
}

/// Gives the tenant its three support roles, and each login the way to act as the one role of its
/// mode. Reading follows the classification of each column; writing follows `WRITABLE`, and the
/// write role reads nothing beyond the open columns of the tables it may write.
pub async fn provision(tenant: &Tenant) -> laravel::Result<()> {
    let database = tenancy::database_of(tenant)?;
    let roles = Roles::of(tenant)?;
    let server = tenancy::admin(None)?;
    let inside = tenancy::admin(Some(&database))?;

    for role in roles.all() {
        create_role(&server, role).await?;
    }
    open_logins(&server, tenant, &roles).await?;
    close_legacy_executor(&server, tenant, &roles).await?;
    grant_reading(&inside, &roles).await
}

/// Whether the tenant has what support access needs: the roles, the logins, and the log it writes to.
pub async fn is_ready(tenant: &Tenant) -> laravel::Result<bool> {
    let roles = Roles::of(tenant)?;
    let server = tenancy::admin(None)?;
    let inside = tenancy::admin(Some(&tenancy::database_of(tenant)?))?;
    let names = roles
        .all()
        .iter()
        .map(|name| name.to_string())
        .chain(logins()?)
        .map(|name| format!("'{name}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let present: Option<i64> = server
        .query(AssertSqlSafe(format!(
            "SELECT count(*) FROM pg_roles WHERE rolname IN ({names})"
        )))
        .scalar()
        .await?;
    let function: Option<bool> = inside
        .query(AssertSqlSafe(format!(
            "SELECT to_regprocedure('{EVENT_FUNCTION}') IS NOT NULL"
        )))
        .scalar()
        .await?;

    Ok(present == Some(6) && function == Some(true))
}

/// Takes the logins' way into a suspended tenant's database away, and ends what they have open.
pub async fn close(tenant: &Tenant) -> laravel::Result<()> {
    let server = tenancy::admin(None)?;
    let database = tenancy::database_of(tenant)?;

    for login in logins()? {
        let exists: Option<i64> = server
            .query("SELECT count(*) FROM pg_roles WHERE rolname = $1")
            .bind(login.clone())
            .scalar()
            .await?;
        if exists != Some(1) {
            continue;
        }

        execute(
            &server,
            format!(r#"REVOKE CONNECT ON DATABASE "{database}" FROM "{login}""#),
        )
        .await?;
        server
            .query("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename = $1 AND datname = $2")
            .bind(login)
            .bind(database.clone())
            .statement()
            .await?;
    }

    Ok(())
}

/// The names of the three logins, in the order of the modes.
fn logins() -> Result<Vec<String>, tenancy::TenancyError> {
    tenancy::SUPPORT_MODES
        .iter()
        .map(|mode| tenancy::support_login(mode))
        .collect()
}

/// A support role signs nobody in, owns nothing, and can set nothing of itself.
async fn create_role(server: &AnyConnection, role: &str) -> laravel::Result<()> {
    execute(
        server,
        format!(
            r#"DO $$ BEGIN CREATE ROLE "{role}" NOLOGIN {NO_POWERS}; EXCEPTION WHEN duplicate_object THEN NULL; END $$;
            ALTER ROLE "{role}" NOLOGIN {STILL_NO_POWERS}"#
        ),
    )
    .await
}

/// Each login is made once for the server, then given the tenant's database and the one role of its
/// mode, and no other. A login that could act as two modes could raise itself from one to the other
/// in mid-session, which only separate logins prevent. Two tenants preparing at once would change
/// the logins together, so one waits for the other.
async fn open_logins(server: &AnyConnection, tenant: &Tenant, roles: &Roles) -> laravel::Result<()> {
    let database = tenancy::database_of(tenant)?;

    execute(
        server,
        "SELECT pg_advisory_lock(hashtext('esas.support_logins'))".to_owned(),
    )
    .await?;
    let opened: laravel::Result<()> = async {
        for mode in tenancy::SUPPORT_MODES {
            let login = tenancy::support_login(mode)?;
            execute(
                server,
                format!(
                    r#"DO $$ BEGIN CREATE ROLE "{login}" NOLOGIN {NO_POWERS}; EXCEPTION WHEN duplicate_object THEN NULL; END $$;
                    -- Ending its sessions, when a tenant is suspended, takes membership of the role.
                    GRANT "{login}" TO CURRENT_USER;
                    ALTER ROLE "{login}" {STILL_NO_POWERS}"#
                ),
            )
            .await?;
            if let Some(password) = credentials::support_password(mode)? {
                let verifier = credentials::scram_verifier(&password)?;
                execute(
                    server,
                    format!(r#"ALTER ROLE "{login}" LOGIN PASSWORD '{verifier}'"#),
                )
                .await?;
            }
        }

        Ok(())
    }
    .await;
    execute(
        server,
        "SELECT pg_advisory_unlock(hashtext('esas.support_logins'))".to_owned(),
    )
    .await?;
    opened?;

    let mut statements = Vec::new();
    for mode in tenancy::SUPPORT_MODES {
        let login = tenancy::support_login(mode)?;
        // A suspended tenant stays closed to support, and opens again when it resumes.
        statements.push(if tenant.status == TenantStatus::Suspended {
            format!(r#"REVOKE CONNECT ON DATABASE "{database}" FROM "{login}""#)
        } else {
            format!(r#"GRANT CONNECT ON DATABASE "{database}" TO "{login}""#)
        });
        for role in roles.all() {
            statements.push(if role == roles.of_mode(mode) {
                format!(r#"GRANT "{role}" TO "{login}""#)
            } else {
                format!(r#"REVOKE "{role}" FROM "{login}""#)
            });
        }
    }

    execute(server, statements.join(";\n")).await
}

/// The first design had one login for all three modes, which could raise itself in mid-session. It
/// is stripped of this tenant, and signs nobody in, wherever it still exists.
async fn close_legacy_executor(server: &AnyConnection, tenant: &Tenant, roles: &Roles) -> laravel::Result<()> {
    let legacy = tenancy::legacy_support_executor()?;
    let database = tenancy::database_of(tenant)?;
    let exists: Option<i64> = server
        .query("SELECT count(*) FROM pg_roles WHERE rolname = $1")
        .bind(legacy.clone())
        .scalar()
        .await?;
    if exists != Some(1) {
        return Ok(());
    }

    let memberships = roles
        .all()
        .map(|role| format!(r#"REVOKE "{role}" FROM "{legacy}""#))
        .join(";\n");
    execute(
        server,
        format!(
            r#"GRANT "{legacy}" TO CURRENT_USER;
            ALTER ROLE "{legacy}" NOLOGIN;
            REVOKE CONNECT ON DATABASE "{database}" FROM "{legacy}";
            {memberships}"#
        ),
    )
    .await?;
    server
        .query("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename = $1")
        .bind(legacy)
        .statement()
        .await?;

    Ok(())
}

/// Grants each role exactly what the classification names of what exists, and takes back anything
/// else it may have been given, in one step.
async fn grant_reading(inside: &AnyConnection, roles: &Roles) -> laravel::Result<()> {
    let function: Option<bool> = inside
        .query(AssertSqlSafe(format!(
            "SELECT to_regprocedure('{EVENT_FUNCTION}') IS NOT NULL"
        )))
        .scalar()
        .await?;
    if function != Some(true) {
        return Err(laravel::Error::msg(
            "the core migration that makes the support log hasn't run for this tenant",
        ));
    }

    let existing = existing_columns(inside).await?;
    let mut statements = Vec::new();

    for role in roles.all() {
        for schema in [CORE, HRMS] {
            statements.push(format!(
                r#"DO $$ BEGIN IF to_regnamespace('{schema}') IS NOT NULL THEN
                    REVOKE ALL ON ALL TABLES IN SCHEMA "{schema}" FROM "{role}";
                    REVOKE ALL ON ALL SEQUENCES IN SCHEMA "{schema}" FROM "{role}";
                    REVOKE ALL ON SCHEMA "{schema}" FROM "{role}";
                END IF; END $$"#
            ));
        }
        statements.push(format!(r#"REVOKE ALL ON FUNCTION {EVENT_FUNCTION} FROM "{role}""#));
    }

    let tables = registry(HRMS);
    for (role, with_sensitive) in [(&roles.read, false), (&roles.read_sensitive, true)] {
        statements.push(format!(r#"GRANT USAGE ON SCHEMA "{CORE}" TO "{role}""#));
        statements.push(format!(r#"GRANT EXECUTE ON FUNCTION {EVENT_FUNCTION} TO "{role}""#));
        if existing.is_empty() {
            continue;
        }
        statements.push(format!(r#"GRANT USAGE ON SCHEMA "{HRMS}" TO "{role}""#));
        for spec in tables {
            if let Some(grant) = column_grant(spec, role, with_sensitive, &existing) {
                statements.push(grant);
            }
        }
    }

    statements.extend(grant_writing(&roles.write, &existing));

    execute(inside, statements.join(";\n")).await
}

/// What the write role may do: look at the open columns of the tables of `WRITABLE`, to find the
/// rows a change is about, and change those tables as the list says. It signs its own entry in the
/// support log in the transaction that commits, so it may run the function that writes it.
fn grant_writing(role: &str, existing: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut statements = vec![
        format!(r#"GRANT USAGE ON SCHEMA "{CORE}" TO "{role}""#),
        format!(r#"GRANT EXECUTE ON FUNCTION {EVENT_FUNCTION} TO "{role}""#),
    ];
    if existing.is_empty() {
        return statements;
    }

    statements.push(format!(r#"GRANT USAGE ON SCHEMA "{HRMS}" TO "{role}""#));
    for spec in WRITABLE {
        statements.extend(write_grants(spec, role, existing));
    }

    statements
}

/// One table of `WRITABLE`, as grants, for what of it exists. A column that is not open is never
/// granted, whatever the list says.
fn write_grants(spec: &WritableSpec, role: &str, existing: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let table = spec.table;
    let (Some(present), Some(open)) = (existing.get(table), open_columns(table)) else {
        return Vec::new();
    };
    if HIDDEN.contains(&table) {
        return Vec::new();
    }
    let named = |columns: Vec<&str>| {
        columns
            .into_iter()
            .filter(|column| open.iter().any(|known| known == column) && present.iter().any(|name| name == column))
            .map(|column| format!(r#""{column}""#))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let readable = named(open.clone());
    if readable.is_empty() {
        return Vec::new();
    }
    let mut statements = vec![format!(
        r#"GRANT SELECT ({readable}) ON "{HRMS}"."{table}" TO "{role}""#
    )];

    if !spec.insert_columns.is_empty() {
        let insertable = named(
            spec.insert_columns
                .iter()
                .copied()
                .filter(|column| *column != "id")
                .collect(),
        );
        statements.push(format!(
            r#"GRANT INSERT ({insertable}) ON "{HRMS}"."{table}" TO "{role}""#
        ));
        // A table that makes its ids from a sequence needs the role to draw from it; one that
        // does not has none to name.
        statements.push(format!(
            r#"DO $$ DECLARE sequence text; BEGIN
                sequence := pg_get_serial_sequence('{HRMS}.{table}', 'id');
                IF sequence IS NOT NULL THEN EXECUTE format('GRANT USAGE ON SEQUENCE %s TO %I', sequence, '{role}'); END IF;
            END $$"#
        ));
    }
    if spec.delete {
        statements.push(format!(r#"GRANT DELETE ON "{HRMS}"."{table}" TO "{role}""#));
    }
    let updatable = named(spec.update_columns.to_vec());
    if !updatable.is_empty() {
        statements.push(format!(
            r#"GRANT UPDATE ({updatable}) ON "{HRMS}"."{table}" TO "{role}""#
        ));
    }

    statements
}

/// The columns of the tables of the schema that are tables, as the database has them.
async fn existing_columns(inside: &AnyConnection) -> laravel::Result<BTreeMap<String, Vec<String>>> {
    let columns: Option<String> = inside
        .query(AssertSqlSafe(format!(
            "SELECT coalesce(json_object_agg(relname, columns), '{{}}')::text FROM (
                 SELECT relname, json_agg(attname ORDER BY attnum) AS columns
                 FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
                 JOIN pg_attribute ON attrelid = pg_class.oid AND attnum > 0 AND NOT attisdropped
                 WHERE nspname = '{HRMS}' AND relkind IN ('r', 'p')
                 GROUP BY relname
             ) AS tables"
        )))
        .scalar()
        .await?;

    Ok(serde_json::from_str(columns.as_deref().unwrap_or("{}"))?)
}

/// What one role may read of one table: the columns the classification names that the table has.
fn column_grant(
    spec: &TableSpec,
    role: &str,
    with_sensitive: bool,
    existing: &BTreeMap<String, Vec<String>>,
) -> Option<String> {
    if HIDDEN.contains(&spec.table) {
        return None;
    }
    let present = existing.get(spec.table)?;
    let named = spec
        .open
        .iter()
        .chain(spec.sensitive.iter().filter(|_| with_sensitive))
        .filter(|column| present.iter().any(|name| name == *column))
        .map(|column| format!(r#""{column}""#))
        .collect::<Vec<_>>();

    (!named.is_empty()).then(|| {
        format!(
            r#"GRANT SELECT ({}) ON "{HRMS}"."{}" TO "{role}""#,
            named.join(", "),
            spec.table
        )
    })
}

/// Runs a statement built from validated names. See the module documentation of `tenancy`.
async fn execute(connection: &AnyConnection, statement: String) -> laravel::Result<()> {
    connection.query(AssertSqlSafe(statement)).unprepared().await?;

    Ok(())
}
