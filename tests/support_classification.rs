//! Support staff read what the classification names and nothing else, so the classification has to
//! name every column the schema has. HRMS belongs to another project and changes without this one
//! hearing of it: when it adds a column this fails, and someone decides whether support may read it.

use std::collections::{BTreeMap, BTreeSet};

use app::actions::tenants;
use app::models::{Tenant, User};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::support::classification::{HIDDEN, TableSpec, registry};
use app::tenancy::{self};
use laravel::testing::prelude::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct Column {
    table: String,
    column: String,
    #[serde(rename = "type")]
    kind: String,
}

/// Every column of every table, view and materialized view of the schema the migrations built.
async fn columns_of_hrms() -> laravel::Result<Vec<Column>> {
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    let tenant = Tenant::find_or_fail(tenant.id).await?;
    let inside = tenancy::admin(Some(tenant.database_name.as_deref().unwrap()))?;

    let columns: Option<String> = inside
        .query(
            "SELECT coalesce(json_agg(json_build_object(
                 'table', class.relname, 'column', attribute.attname,
                 'type', format_type(attribute.atttypid, attribute.atttypmod)
             ) ORDER BY class.relname, attribute.attnum), '[]')::text
             FROM pg_class class
             JOIN pg_namespace ON pg_namespace.oid = class.relnamespace
             JOIN pg_attribute attribute ON attribute.attrelid = class.oid
             WHERE pg_namespace.nspname = 'hrms' AND class.relkind IN ('r', 'p', 'v', 'm', 'f')
             AND attribute.attnum > 0 AND NOT attribute.attisdropped",
        )
        .scalar()
        .await?;

    Ok(serde_json::from_str(columns.as_deref().unwrap_or("[]"))?)
}

fn app_with_hrms() -> Application {
    app::testing::configure()
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
        })
        .create()
}

fn spec(table: &str) -> Option<&'static TableSpec> {
    registry("hrms").iter().find(|spec| spec.table == table)
}

/// A first guess for whoever has to decide about new columns: only plain keys, codes, states and
/// record dates are proposed as open.
fn proposal(columns: &[&Column]) -> String {
    let mut open = Vec::new();
    let mut sensitive = Vec::new();
    for column in columns {
        let name = column.column.as_str();
        let plain = matches!(
            name,
            "id" | "tenant_id" | "code" | "status" | "created_at" | "updated_at" | "deleted_at"
        ) || name.ends_with("_id");
        if plain { &mut open } else { &mut sensitive }.push(format!("\"{name}\""));
    }

    format!(
        "TableSpec {{ table: \"{}\", open: &[{}], sensitive: &[{}] }},",
        columns[0].table,
        open.join(", "),
        sensitive.join(", ")
    )
}

#[laravel::test(app = app_with_hrms)]
async fn every_column_of_the_hrms_schema_is_open_sensitive_or_hidden(_app: Application) -> laravel::Result<()> {
    let columns = columns_of_hrms().await?;
    assert!(
        columns.len() > 100,
        "the HRMS migrations built almost nothing: {} columns",
        columns.len()
    );

    let mut unclassified: BTreeMap<&str, Vec<&Column>> = BTreeMap::new();
    for column in &columns {
        if HIDDEN.contains(&column.table.as_str()) {
            continue;
        }
        let known = spec(&column.table).is_some_and(|spec| {
            spec.open.contains(&column.column.as_str()) || spec.sensitive.contains(&column.column.as_str())
        });
        if !known {
            unclassified.entry(&column.table).or_default().push(column);
        }
    }

    let present: BTreeSet<(&str, &str)> = columns
        .iter()
        .map(|column| (column.table.as_str(), column.column.as_str()))
        .collect();
    let mut stale = Vec::new();
    for spec in registry("hrms") {
        for name in spec.open.iter().chain(spec.sensitive) {
            if !present.contains(&(spec.table, *name)) {
                stale.push(format!("{}.{name}", spec.table));
            }
        }
    }

    let mut report = String::new();
    for (table, columns) in &unclassified {
        report.push_str(&format!("\n{table}:"));
        for column in columns {
            report.push_str(&format!("\n    {} ({})", column.column, column.kind));
        }
        report.push_str(&format!("\n  proposal: {}", proposal(columns)));
    }
    assert!(
        unclassified.is_empty() && stale.is_empty(),
        "{} columns are not classified, and the registry names {} that the schema does not have: {stale:?}\n{report}",
        unclassified.values().map(Vec::len).sum::<usize>(),
        stale.len()
    );

    Ok(())
}

/// Columns that identify a person, hold money, or open an account, in the tables they are in. A
/// wrong guess here makes support read what it must not, so each is named rather than matched.
const SENSITIVE: &[(&str, &str)] = &[
    // Salary and everything paid.
    ("salaries", "basic"),
    ("salaries", "fixed_allowance"),
    ("salaries", "variable_allowance"),
    ("salaries", "grade"),
    ("salaries", "effective_from"),
    ("payroll_snapshot_lines", "amount"),
    ("payroll_snapshot_lines", "employee_name"),
    ("payroll_snapshots", "total"),
    ("payroll_exports", "payload"),
    ("reimbursement_claims", "amount"),
    ("reimbursement_claims", "approved_amount"),
    ("reimbursement_claims", "receipt_path"),
    ("cash_advances", "principal"),
    ("cash_advances", "reason"),
    ("earned_wage_withdrawals", "amount"),
    ("accounting_deliveries", "body"),
    // Identity, tax and social security numbers, and contact details.
    ("employee_identities", "data"),
    ("employee_identities", "nik_index"),
    ("statutory_profiles", "tax_borne"),
    ("statutory_profiles", "tax_residency"),
    ("statutory_exclusions", "reason"),
    ("employees", "email"),
    ("employees", "phone"),
    ("employees", "address"),
    ("employees", "birth_date"),
    ("employees", "gender"),
    ("employee_access", "email"),
    ("employee_documents", "name"),
    ("employee_documents", "path"),
    ("employee_documents", "sha256"),
    ("employee_history", "changes"),
    ("profile_change_requests", "data"),
    ("profile_change_requests", "evidence_path"),
    // Leave and sick leave.
    ("leave_requests", "reason"),
    ("leave_requests", "attachment_name"),
    ("leave_requests", "attachment_path"),
    // Faces, places and devices of a person.
    ("face_references", "reference"),
    ("punches", "selfie_path"),
    ("punches", "face_similarity"),
    ("punches", "face_status"),
    ("punches", "latitude"),
    ("punches", "longitude"),
    ("punches", "ip"),
    // Candidates and their documents.
    ("ats_candidates", "full_name"),
    ("ats_candidates", "email"),
    ("ats_candidates", "phone"),
    ("ats_candidates", "birth_date"),
    ("ats_candidates", "cv_path"),
    ("ats_candidates", "cv_name"),
    ("ats_candidates", "cv_sha256"),
    ("ats_candidates", "shared_cv_path"),
    ("ats_offers", "salary"),
    ("ats_offers", "letter"),
    ("ats_requisitions", "salary_min"),
    ("ats_requisitions", "salary_max"),
    ("ats_scorecards", "scores"),
    ("ats_scorecards", "note"),
    // Appraisal and learning results.
    ("performance_results", "kpi_score"),
    ("performance_results", "raw_score"),
    ("performance_results", "calibrated_score"),
    ("performance_results", "potential"),
    ("performance_results", "response"),
    ("performance_participants", "potential"),
    ("performance_participants", "plan_note"),
    ("performance_goals", "title"),
    ("performance_goals", "description"),
    ("performance_feedback", "body"),
    ("performance_feedback", "author_sub"),
    ("performance_private_notes", "body"),
    ("performance_anonymous_responses", "answers"),
    ("lms_questions", "correct"),
    ("lms_quiz_attempts", "answers"),
    ("lms_quiz_attempts", "passed"),
    // Secrets and keys.
    ("attendance_machines", "secret"),
    ("attendance_machines", "unknown_pins"),
    ("machine_pins", "pin"),
    ("integration_subscriptions", "sealed_secret"),
    ("integration_subscriptions", "previous_secret"),
    ("accounting_endpoints", "signing_secret"),
    ("receipt_reader_settings", "signing_secret"),
    ("earned_wage_settings", "provider_secret"),
    ("payroll_exports", "idempotency_key"),
];

#[laravel::test]
async fn sensitive_columns_include_salary_identity_bank_biometric_and_candidate_data(_app: Application) {
    let mut open = Vec::new();
    let mut unnamed = Vec::new();
    for (table, column) in SENSITIVE {
        let readable = spec(table).is_some_and(|spec| spec.open.contains(column));
        let held_back = HIDDEN.contains(table) || spec(table).is_some_and(|spec| spec.sensitive.contains(column));
        if readable {
            open.push(format!("{table}.{column}"));
        } else if !held_back {
            unnamed.push(format!("{table}.{column}"));
        }
    }

    assert!(open.is_empty(), "these are open to every session: {open:?}");
    assert!(unnamed.is_empty(), "these are not classified at all: {unnamed:?}");
}

/// Words that make a column suspect. A column that has one and is still open is listed below with
/// the reason it is open.
const SUSPECT: &[&str] = &[
    "salary",
    "gaji",
    "nik",
    "npwp",
    "bpjs",
    "password",
    "secret",
    "token",
    "hash",
    "sha256",
    "key",
    "account",
    "bank",
    "phone",
    "email",
    "birth",
    "address",
    "alamat",
    "face",
    "selfie",
    "cv",
    "resume",
    "candidate",
    "pin",
    "evidence",
    "attachment",
    "reason",
    "note",
    "body",
    "description",
    "answers",
    "score",
    "amount",
    "fee",
    "total",
    "principal",
    "latitude",
    "longitude",
    "ip",
    "ssid",
    "bssid",
    "path",
    "url",
    "link",
    "serial",
    "payload",
    "gender",
    "title",
];

/// What looks sensitive by name and is not: a short code, or a flag that says whether something is
/// switched on, with no value in it.
const OPEN_ON_PURPOSE: &[(&str, &str)] = &[
    // A category such as `replacement`, picked from a list.
    ("ats_requisitions", "reason"),
    // Whether the person asked for email, not the address.
    ("notification_preferences", "email"),
    // A job title is what the company calls the position, which is open.
    ("positions", "title"),
    // The name of the key of a metric, not a cryptographic key.
    ("analytics_metric_certifications", "metric_key"),
    // Flags and settings that say whether something is required or on, with no value in them.
    ("ats_onboarding_tasks", "requires_evidence"),
    ("ats_onboarding_template_items", "requires_evidence"),
    ("employment_changes", "affects_salary"),
    ("leave_types", "needs_attachment"),
    ("kiosk_devices", "face_policy"),
    ("lms_quizzes", "pass_score"),
    // Who bears a fee, as a code, and a title the company gives a vacancy.
    ("earned_wage_withdrawals", "fee_bearer"),
    ("ats_requisitions", "position_title"),
    // When a selfie was erased, not the selfie.
    ("punches", "selfie_purged_at"),
];

#[laravel::test]
async fn no_open_column_is_named_like_something_sensitive(_app: Application) {
    let mut suspects = Vec::new();
    for spec in registry("hrms") {
        for column in spec.open {
            // A key is named after what it points to.
            let named = !column.ends_with("_id") && column.split('_').any(|word| SUSPECT.contains(&word));
            if named && !OPEN_ON_PURPOSE.contains(&(spec.table, *column)) {
                suspects.push(format!("{}.{column}", spec.table));
            }
        }
    }

    assert!(
        suspects.is_empty(),
        "open, and named like something sensitive: {suspects:?}"
    );
}

#[laravel::test]
async fn the_registry_is_consistent(_app: Application) {
    let mut seen = BTreeSet::new();
    for spec in registry("hrms") {
        assert!(seen.insert(spec.table), "`{}` is classified twice", spec.table);
        assert!(
            !HIDDEN.contains(&spec.table),
            "`{}` is hidden and classified",
            spec.table
        );
        assert!(
            !spec.open.is_empty() || !spec.sensitive.is_empty(),
            "`{}` classifies no columns; hide it instead",
            spec.table
        );
        for name in spec.open {
            assert!(
                !spec.sensitive.contains(name),
                "{}.{name} is both open and sensitive",
                spec.table
            );
        }
        for list in [spec.open, spec.sensitive] {
            let unique: BTreeSet<_> = list.iter().collect();
            assert_eq!(unique.len(), list.len(), "`{}` lists a column twice", spec.table);
            assert!(
                list.iter()
                    .all(|name| name.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_')))
            );
        }
        assert!(
            spec.table
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
        );
    }
}

#[laravel::test]
async fn an_application_nobody_classified_has_nothing_to_read(_app: Application) {
    for schema in [
        "core", "fatms", "gams", "pos", "erekrut", "cosmus", "aitools", "tenancy", "public", "",
    ] {
        assert!(registry(schema).is_empty(), "`{schema}` has no classification yet");
    }
}

#[laravel::test]
async fn the_tables_nobody_reads_include_the_audit_trail_and_the_outbox(_app: Application) {
    for table in [
        "audit_events",
        "audit_corrections",
        "audit_legal_holds",
        "idempotency_keys",
        "migrations",
        "outbox_events",
    ] {
        assert!(HIDDEN.contains(&table), "`{table}` can be read");
    }
}
