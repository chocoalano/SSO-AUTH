//! `tenants:audit-privileges` also answers for the append-only triggers: the logs of support access
//! are only as good as the triggers that refuse to change them, and a role that owns a table can
//! switch them off without any privilege looking different. Run against a real server with the real
//! HRMS migrations, because the triggers of HRMS's audit tables come from there.

use app::actions::tenants;
use app::models::{Tenant, User};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::{self};
use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, AnyConnection};
use laravel::testing::prelude::*;

fn app_with_hrms() -> Application {
    app::testing::configure()
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
        })
        .create()
}

async fn tenant_with_hrms(slug: &str) -> laravel::Result<Tenant> {
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, slug, slug).await?;
    tenants::activate(&tenant, "hrms").await?;

    Tenant::find_or_fail(tenant.id).await
}

/// Where a table is: in the account database, as the test's own connection has it, or in a tenant's.
enum Place {
    Platform,
    Tenant(AnyConnection),
}

impl Place {
    fn of(tenant: &Tenant) -> laravel::Result<Self> {
        tenancy::admin(Some(tenant.database_name.as_deref().unwrap())).map(Self::Tenant)
    }

    async fn run(&self, sql: impl Into<String>) -> laravel::Result<()> {
        let sql = sql.into();

        match self {
            Self::Platform => {
                db::transaction(async |tx| {
                    tx.query(AssertSqlSafe(sql)).unprepared().await?;

                    Ok(())
                })
                .await
            }
            Self::Tenant(connection) => {
                connection.query(AssertSqlSafe(sql)).unprepared().await?;

                Ok(())
            }
        }
    }

    async fn text(&self, sql: String) -> laravel::Result<Option<String>> {
        match self {
            Self::Platform => db::transaction(async |tx| tx.query(AssertSqlSafe(sql)).scalar().await).await,
            Self::Tenant(connection) => connection.query(AssertSqlSafe(sql)).scalar().await,
        }
    }
}

/// One trigger as it stands: the table it is on (`schema.table`), its name, and the statement that
/// makes it again.
struct Trigger {
    table: String,
    name: String,
    definition: String,
}

impl Trigger {
    fn label(&self) -> String {
        format!("{}.{}", self.table, self.name)
    }

    async fn switch(&self, place: &Place, how: &str) -> laravel::Result<()> {
        place
            .run(format!("ALTER TABLE {} {how} TRIGGER {}", self.table, self.name))
            .await
    }

    async fn drop(&self, place: &Place) -> laravel::Result<()> {
        place.run(format!("DROP TRIGGER {} ON {}", self.name, self.table)).await
    }

    async fn restore(&self, place: &Place) -> laravel::Result<()> {
        place.run(self.definition.clone()).await
    }
}

async fn triggers(place: &Place, tables: &str) -> laravel::Result<Vec<Trigger>> {
    let listed = place
        .text(format!(
            "SELECT coalesce(json_agg(json_build_array(n.nspname || '.' || c.relname, t.tgname, pg_get_triggerdef(t.oid))
                    ORDER BY n.nspname, c.relname, t.tgname), '[]')::text
             FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE NOT t.tgisinternal AND {tables}"
        ))
        .await?;
    let listed: Vec<(String, String, String)> = serde_json::from_str(&listed.unwrap_or_default())?;

    Ok(listed
        .into_iter()
        .map(|(table, name, definition)| Trigger {
            table,
            name,
            definition,
        })
        .collect())
}

/// The triggers the platform's own logs are held by, in the database of accounts.
async fn platform_triggers(place: &Place) -> laravel::Result<Vec<Trigger>> {
    triggers(
        place,
        "pg_table_is_visible(c.oid) AND c.relname LIKE 'support\\_%' AND c.relkind = 'r'",
    )
    .await
}

/// The triggers of a tenant's log of support access and of HRMS's audit tables.
async fn tenant_triggers(place: &Place) -> laravel::Result<Vec<Trigger>> {
    triggers(
        place,
        "(n.nspname = 'core' AND c.relname = 'support_events')
         OR (n.nspname = 'hrms' AND c.relname IN ('audit_events', 'audit_corrections', 'audit_legal_holds'))",
    )
    .await
}

/// Breaks `trigger` each way the audit has to see, and asks for the audit after each.
async fn every_change_to_a_trigger_is_reported(
    app: &Application,
    place: &Place,
    trigger: &Trigger,
    whose: &str,
) -> laravel::Result<()> {
    for (how, wording) in [
        ("DISABLE", "dimatikan (tgenabled = D)"),
        ("ENABLE REPLICA", "tgenabled = R, seharusnya O"),
        ("ENABLE ALWAYS", "tgenabled = A, seharusnya O"),
    ] {
        trigger.switch(place, how).await?;
        let audit = app.command("tenants:audit-privileges").await;
        audit.assert_failed();
        let output = audit.error_output();
        assert!(
            output.contains(&trigger.label()) && output.contains(wording) && output.contains(whose),
            "{how} {}: {output}",
            trigger.label()
        );
        trigger.switch(place, "ENABLE").await?;
        app.command("tenants:audit-privileges").await.assert_successful();
    }

    trigger.drop(place).await?;
    let audit = app.command("tenants:audit-privileges").await;
    audit.assert_failed();
    let output = audit.error_output();
    assert!(
        output.contains(&trigger.label()) && output.contains("hilang") && output.contains(whose),
        "DROP {}: {output}",
        trigger.label()
    );
    trigger.restore(place).await?;
    app.command("tenants:audit-privileges").await.assert_successful();

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_audit_has_nothing_to_say_while_every_append_only_trigger_is_in_place(
    app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;

    let platform = platform_triggers(&Place::Platform).await?;
    let names: Vec<String> = platform.iter().map(Trigger::label).collect();
    for expected in [
        "public.support_events.support_events_append_only",
        "public.support_sessions.support_sessions_no_delete",
        "public.support_statements.support_statements_finish_once",
        "public.support_change_requests.support_changes_move_forward",
        "public.support_operations.support_operations_no_truncate",
        "public.support_operation_approvals.support_approvals_start_pending",
    ] {
        assert!(names.iter().any(|name| name == expected), "{expected} not in {names:?}");
    }
    let kept = tenant_triggers(&Place::of(&tenant)?).await?;
    let names: Vec<String> = kept.iter().map(Trigger::label).collect();
    for expected in [
        "core.support_events.support_events_append_only",
        "core.support_events.support_events_no_truncate",
        "hrms.audit_events.audit_events_append_only",
        "hrms.audit_corrections.audit_corrections_no_truncate",
        "hrms.audit_legal_holds.audit_legal_holds_release_only",
    ] {
        assert!(names.iter().any(|name| name == expected), "{expected} not in {names:?}");
    }

    app.command("tenants:audit-privileges").await.assert_successful();

    Ok(())
}

/// Every trigger the database has on a platform log, not only the ones the test knows by name: a
/// trigger added later that the audit does not list is found here.
#[laravel::test(app = app_with_hrms)]
async fn a_platform_log_trigger_that_is_off_or_gone_fails_the_audit(app: Application) -> laravel::Result<()> {
    tenant_with_hrms("maju-jaya").await?;
    let place = Place::Platform;
    let all = platform_triggers(&place).await?;
    assert!(all.len() >= 20, "{} triggers found", all.len());

    for trigger in &all {
        every_change_to_a_trigger_is_reported(&app, &place, trigger, "platform").await?;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_tenant_log_trigger_that_is_off_or_gone_fails_the_audit_and_names_the_tenant(
    app: Application,
) -> laravel::Result<()> {
    tenant_with_hrms("maju-jaya").await?;
    let second = tenant_with_hrms("pt-lain").await?;
    let place = Place::of(&second)?;
    let all = tenant_triggers(&place).await?;
    assert!(all.len() >= 9, "{} triggers found", all.len());

    for trigger in &all {
        every_change_to_a_trigger_is_reported(&app, &place, trigger, "pt-lain").await?;
    }

    Ok(())
}

/// The record of support access in a tenant must be there: a tenant that has lost the table has no
/// trigger to check, and that is no reason for the audit to say nothing.
#[laravel::test(app = app_with_hrms)]
async fn a_tenant_without_its_record_of_support_access_fails_the_audit(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let place = Place::of(&tenant)?;

    place
        .run("ALTER TABLE core.support_events RENAME TO support_events_away")
        .await?;
    let audit = app.command("tenants:audit-privileges").await;
    audit.assert_failed();
    let output = audit.error_output();
    assert!(
        output.contains("maju-jaya") && output.contains("`core.support_events` tidak ada"),
        "{output}"
    );

    place
        .run("ALTER TABLE core.support_events_away RENAME TO support_events")
        .await?;
    app.command("tenants:audit-privileges").await.assert_successful();

    Ok(())
}

/// A tenant whose `hrms` schema has none of the tables support may write to (HRMS not migrated yet)
/// is a tenant the audit has nothing to say about there, not one that stops it with an error.
#[laravel::test]
async fn the_audit_runs_on_a_tenant_whose_hrms_tables_are_not_there_yet(app: Application) -> laravel::Result<()> {
    tenant_with_hrms("maju-jaya").await?;

    let audit = app.command("tenants:audit-privileges").await;

    audit.assert_successful();
    assert!(
        !audit.error_output().contains("does not exist"),
        "{}",
        audit.error_output()
    );

    Ok(())
}
