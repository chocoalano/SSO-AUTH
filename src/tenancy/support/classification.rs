//! Which columns of an application's schema support staff may read. A column is open, sensitive,
//! or in a table nobody reads. One that is none of these has no privilege at all, so a column an
//! application adds later stays closed until someone decides about it.
//!
//! When in doubt a column is sensitive, and a table whose content is unclear is hidden: reading
//! less costs a support session a question, reading more costs a tenant its privacy.

/// One table and what is known about its columns.
pub struct TableSpec {
    pub table: &'static str,
    /// Read by every support session.
    pub open: &'static [&'static str],
    /// Read only by a session opened for it, with a reason.
    pub sensitive: &'static [&'static str],
}

/// Tables of the application schemas that no support role ever reads, whatever the columns.
pub const HIDDEN: &[&str] = &[
    // The trail of what people did, and what the application keeps to deliver and to replay.
    "audit_events",
    "audit_corrections",
    "audit_legal_holds",
    "idempotency_keys",
    "migrations",
    "outbox_events",
    "inbox_events",
    "webhook_deliveries",
    // The orders the platform itself gave, and the names of the operators who gave them: kept where only
    // the platform's own record is read, until the owner has looked at them.
    "support_calls",
    // Biometric templates: nothing a support session needs is worth holding them.
    "face_references",
    // What the product promises nobody sees: answers without a name, and a manager's own notes.
    "performance_anonymous_responses",
    "performance_private_notes",
    // Credentials. A session that may read personal data has no business reading these.
    "machine_pins",
    "attendance_machines",
    "integration_subscriptions",
    "accounting_endpoints",
    "receipt_reader_settings",
    "earned_wage_settings",
];

/// One table the write role may change, and exactly how.
pub struct WritableSpec {
    pub table: &'static str,
    /// The columns a new row may set; none means no new rows. Each must be open, and none a key the
    /// table gives itself (`id`). What decides who approves or who is above whom (a department's head
    /// and parent, a position's department) is never here: a new row there is a proposal to move
    /// authority, and it has an operation of the application.
    pub insert_columns: &'static [&'static str],
    /// Only for a table nothing else points at, since a cascade deletes with the owner's rights.
    pub delete: bool,
    /// The only columns an `UPDATE` may set. Each must be open, and none a key.
    pub update_columns: &'static [&'static str],
}

/// What support staff may change, after a second person has approved it. When in doubt a table or
/// a column is not here. Left out on purpose:
///
/// - `roles`, `model_has_roles`, `model_has_permissions`, `role_has_permissions`, `permissions`:
///   who may do what. A change there is an operation of the application, with its rules and its
///   audit, not a statement.
/// - `employee_access`: it links an employee to an account of the platform, and a wrong link is
///   access to someone else's data.
/// - `employees.status`, `user_id`, `employee_number`, `department`, `position`, `branch`,
///   `deleted_at`: the application's own rules (leaving, linking, numbering, history) hang on them.
/// - `reporting_lines` and everything about pay, attendance, leave, hiring and appraisal.
/// - Deleting anything, and new employees.
/// - `departments.head_employee_id` and `parent_id`, `positions.department_id` in a new row: the
///   application chooses approvers and audiences by them, so a new department that names its head
///   would move approval. The columns a new row may set are listed in `insert_columns`, not "every
///   open column".
///
/// A known limit: a department's `name` is a business key of the application (the head is looked up
/// by it), so renaming and archiving departments can still change who approves. The second person,
/// the preview and the permanent log are what stand between.
pub const WRITABLE: &[WritableSpec] = &[
    WritableSpec {
        table: "departments",
        insert_columns: &["tenant_id", "code", "name", "created_at", "updated_at"],
        delete: false,
        update_columns: &["name", "archived_at", "updated_at"],
    },
    WritableSpec {
        table: "positions",
        insert_columns: &[
            "tenant_id",
            "code",
            "title",
            "level",
            "quota",
            "created_at",
            "updated_at",
        ],
        delete: false,
        update_columns: &["title", "quota", "archived_at", "updated_at"],
    },
    WritableSpec {
        table: "employees",
        insert_columns: &[],
        delete: false,
        update_columns: &["full_name", "hire_date", "updated_at"],
    },
];

/// The columns a new row of a writable table may set, and what a change reports back: the open
/// columns, with `id` first. `None` for a table that is not writable or not classified.
pub fn open_columns(table: &str) -> Option<Vec<&'static str>> {
    let spec = registry("hrms").iter().find(|spec| spec.table == table)?;
    let mut columns = vec!["id"];
    columns.extend(spec.open.iter().filter(|column| **column != "id"));

    Some(columns)
}

/// What is known of the tables of one application's schema. Only HRMS has been classified.
pub fn registry(schema: &str) -> &'static [TableSpec] {
    match schema {
        "hrms" => HRMS,
        _ => &[],
    }
}

/// Open: keys, codes, states, names of what the company defines (departments, positions, shifts,
/// leave types), and when things happened. Sensitive: everything about a person's pay, identity,
/// contact, location, leave reasons, appraisal, and candidates, and anything written in free text.
#[rustfmt::skip]
const HRMS: &[TableSpec] = &[
    TableSpec {
        table: "accounting_deliveries",
        open: &[
            "id", "tenant_id", "event_name", "correlation_id", "status", "attempts", "resends", "next_attempt_at",
            "last_attempt_at", "last_status", "accepted_at", "failed_at", "created_at", "updated_at",
            "last_latency_ms",
        ],
        sensitive: &["idempotency_key", "subject", "body", "last_error"],
    },
    TableSpec {
        table: "analytics_anomaly_findings",
        open: &[
            "id", "tenant_id", "public_id", "rule", "actor_sub", "window_start", "window_end", "count", "severity",
            "status", "handled_by_sub", "handled_at", "created_at", "updated_at",
        ],
        sensitive: &["evidence", "note"],
    },
    TableSpec {
        table: "analytics_metric_certifications",
        open: &[
            "id", "tenant_id", "metric_key", "version", "state", "owner_sub", "certified_by_sub", "certified_at",
            "created_at", "updated_at",
        ],
        sensitive: &["validation_note"],
    },
    TableSpec {
        table: "analytics_report_definitions",
        open: &["id", "tenant_id", "public_id", "owner_sub", "visibility", "archived_at", "created_at", "updated_at"],
        sensitive: &["name"],
    },
    TableSpec {
        table: "analytics_report_runs",
        open: &[
            "id", "tenant_id", "public_id", "definition_id", "report_version", "dataset", "kind", "status",
            "requested_by_sub", "row_count", "as_of", "certification", "output_expires_at", "correlation_id",
            "finished_at", "created_at", "updated_at",
        ],
        sensitive: &["params", "effective_scope", "purpose", "lineage", "output_file", "error"],
    },
    TableSpec {
        table: "analytics_report_versions",
        open: &[
            "id", "tenant_id", "definition_id", "version", "dataset", "retain_days", "created_by_sub", "created_at",
            "updated_at",
        ],
        sensitive: &["fields", "filters", "group_by", "aggregates", "order_by"],
    },
    TableSpec {
        table: "analytics_settings",
        open: &[
            "id", "tenant_id", "privacy_threshold", "output_retention_days", "confidential_needs_approval",
            "created_at", "updated_at", "anomaly_burst_accesses", "anomaly_distinct_employees", "anomaly_refusals",
            "anomaly_burst_minutes", "export_hours_from", "export_hours_until", "export_weekend_rest",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "announcement_reads",
        open: &[
            "id", "tenant_id", "announcement_id", "employee_id", "version", "read_at", "created_at", "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "announcement_votes",
        open: &["id", "tenant_id", "announcement_id", "employee_id", "created_at", "updated_at"],
        sensitive: &["choice"],
    },
    TableSpec {
        table: "announcements",
        open: &[
            "id", "tenant_id", "audience", "branch_id", "department", "version", "published_at", "withdrawn_at",
            "created_by_sub", "created_at", "updated_at", "publish_at",
        ],
        sensitive: &["title", "body", "poll_question", "poll_options", "attachment_path", "attachment_name"],
    },
    TableSpec {
        table: "approval_delegations",
        open: &[
            "id", "tenant_id", "manager_id", "delegate_id", "starts_on", "ends_on", "created_by_sub", "revoked_at",
            "created_at", "updated_at",
        ],
        sensitive: &["reason"],
    },
    TableSpec {
        table: "approval_limits",
        open: &["id", "tenant_id", "queue", "hours", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "approval_requests",
        open: &[
            "id", "tenant_id", "subject", "subject_id", "employee_id", "requested_by_sub", "state", "created_at",
            "updated_at", "rule_version", "hours", "on_overdue",
        ],
        sensitive: &["title", "detail", "evidence_url", "checks", "adjustable_amount"],
    },
    TableSpec {
        table: "approval_rules",
        open: &[
            "id", "tenant_id", "subject", "levels", "created_at", "updated_at", "hours", "on_overdue", "version",
            "department_head", "hr", "finance",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "approval_steps",
        open: &[
            "id", "tenant_id", "request_id", "level", "approver_id", "standing_in_for", "approved", "decided_by_sub",
            "decided_at", "created_at", "updated_at", "due_at", "reminded_at", "overdue_at", "pool",
        ],
        sensitive: &["note"],
    },
    TableSpec {
        table: "ats_applications",
        open: &[
            "id", "tenant_id", "candidate_id", "requisition_id", "stage_id", "status", "version", "changed_at",
            "created_at", "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "ats_candidates",
        open: &[
            "id", "tenant_id", "status", "talent_pool", "closed_on", "merged_into_id", "created_by_sub", "created_at",
            "updated_at", "purged_on",
        ],
        sensitive: &[
            "full_name", "email", "email_hash", "phone", "phone_hash", "birth_date", "source", "source_note",
            "cv_path", "cv_name", "cv_mime", "cv_sha256", "client_key", "shared_cv_path", "shared_cv_name",
            "shared_cv_mime", "shared_cv_sha256",
        ],
    },
    TableSpec {
        table: "ats_channel_posts",
        open: &["id", "tenant_id", "requisition_id", "posted_on", "created_by_sub", "created_at", "updated_at"],
        sensitive: &["channel", "link", "client_key"],
    },
    TableSpec {
        table: "ats_consents",
        open: &[
            "id", "tenant_id", "candidate_id", "text_version", "method", "obtained_on", "expires_on",
            "recorded_by_sub", "created_at", "updated_at", "withdrawn_by_request_id",
        ],
        sensitive: &["evidence_path", "evidence_mime", "evidence_sha256"],
    },
    TableSpec {
        table: "ats_conversions",
        open: &[
            "id", "tenant_id", "application_id", "candidate_id", "requisition_id", "employee_id", "mode",
            "start_date", "converted_by_sub", "created_at", "updated_at", "seat_returned_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "ats_data_requests",
        open: &[
            "id", "tenant_id", "candidate_id", "kind", "method", "received_on", "recorded_by_sub", "cancelled_at",
            "fulfilled_at", "created_at", "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "ats_interviewers",
        open: &["id", "tenant_id", "interview_id", "employee_id", "created_at", "updated_at", "reminded_on"],
        sensitive: &[],
    },
    TableSpec {
        table: "ats_interviews",
        open: &[
            "id", "tenant_id", "application_id", "starts_at", "ends_at", "cancelled_at", "created_by_sub",
            "created_at", "updated_at", "revision",
        ],
        sensitive: &["place", "note", "criteria", "client_key"],
    },
    TableSpec {
        table: "ats_offers",
        open: &[
            "id", "tenant_id", "application_id", "version", "status", "start_date", "expires_on", "template_id",
            "provider", "approval_request_id", "created_by_sub", "sent_by_sub", "sent_at", "responded_at",
            "reminded_on", "created_at", "updated_at",
        ],
        sensitive: &["job_title", "salary", "letter", "provider_reference", "response_reason", "client_key"],
    },
    TableSpec {
        table: "ats_onboarding_tasks",
        open: &[
            "id", "tenant_id", "conversion_id", "employee_id", "position", "task_group", "kind", "due_on",
            "owner_employee_id", "requires_evidence", "status", "done_by_sub", "done_at", "reminded_on",
            "escalated_on", "created_at", "updated_at",
        ],
        sensitive: &[
            "title", "depends_on", "note", "amount", "evidence_path", "evidence_name", "evidence_mime",
            "evidence_sha256",
        ],
    },
    TableSpec {
        table: "ats_onboarding_template_items",
        open: &[
            "id", "tenant_id", "template_id", "position", "task_group", "kind", "due_days", "owner_employee_id",
            "requires_evidence", "created_at", "updated_at",
        ],
        sensitive: &["title", "depends_on"],
    },
    TableSpec {
        table: "ats_onboarding_templates",
        open: &["id", "tenant_id", "department_id", "created_at", "updated_at"],
        sensitive: &["name"],
    },
    TableSpec {
        table: "ats_requisitions",
        open: &[
            "id", "tenant_id", "number", "department_id", "position_title", "headcount", "hired_count", "reason",
            "target_date", "status", "requested_by_sub", "requested_by_employee_id", "approval_request_id",
            "decided_by_sub", "decided_at", "opened_at", "closed_at", "created_at", "updated_at", "filled_while_held",
        ],
        sensitive: &[
            "title", "reason_note", "salary_min", "salary_max", "client_key", "decision_note", "close_reason",
        ],
    },
    TableSpec {
        table: "ats_retention_settings",
        open: &["id", "tenant_id", "months", "mode", "updated_by_sub", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "ats_scorecards",
        open: &[
            "id", "tenant_id", "application_id", "interview_id", "evaluator_employee_id", "submitted_at",
            "created_at", "updated_at",
        ],
        sensitive: &["scores", "total", "note"],
    },
    TableSpec {
        table: "ats_source_costs",
        open: &["id", "tenant_id", "source", "spent_on", "recorded_by_sub", "created_at", "updated_at"],
        sensitive: &["amount", "note", "client_key"],
    },
    TableSpec {
        table: "ats_stage_history",
        open: &["id", "tenant_id", "application_id", "event", "to_stage_id", "by_sub", "at"],
        sensitive: &["from_stage_name", "to_stage_name", "reason"],
    },
    TableSpec {
        table: "ats_stages",
        open: &["id", "tenant_id", "requisition_id", "position", "kind", "created_at", "updated_at"],
        sensitive: &["name"],
    },
    TableSpec {
        table: "attendance_corrections",
        open: &[
            "id", "tenant_id", "employee_id", "work_date", "roster_entry_id", "clock_in", "clock_out", "status",
            "requested_by_sub", "decided_by_sub", "decided_at", "created_at", "updated_at",
        ],
        sensitive: &["reason", "evidence_path", "evidence_name", "decision_note"],
    },
    TableSpec {
        table: "attendance_network_settings",
        open: &["id", "tenant_id", "created_at", "updated_at"],
        sensitive: &["allowed_networks"],
    },
    TableSpec {
        table: "attendance_sites",
        open: &[
            "id", "tenant_id", "name", "branch_id", "radius_m", "zone", "archived_at", "created_at", "updated_at",
            "network_rule",
        ],
        sensitive: &["latitude", "longitude", "allowed_networks", "wifi_networks"],
    },
    TableSpec {
        table: "audit_retention_rules",
        open: &["id", "tenant_id", "category", "years", "set_by_sub", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "branch_grants",
        open: &["id", "tenant_id", "user_id", "branch_id", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "cash_advance_installments",
        open: &[
            "id", "tenant_id", "advance_id", "number", "period", "status", "cutoff_id", "created_at", "updated_at",
        ],
        sensitive: &["amount", "note", "principal_part", "interest_part"],
    },
    TableSpec {
        table: "cash_advance_policies",
        open: &[
            "id", "tenant_id", "ceiling_months", "max_tenor", "max_open", "min_service_months", "deduction_percent",
            "created_at", "updated_at", "interest_bps_per_year", "max_interest_bps",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "cash_advances",
        open: &[
            "id", "tenant_id", "employee_id", "tenor", "status", "requested_by_sub", "disbursed_on",
            "disbursed_by_sub", "settled_on", "created_at", "updated_at",
        ],
        sensitive: &["principal", "reason", "disbursed_ref", "interest_bps", "interest_total"],
    },
    TableSpec {
        table: "collective_leave_days",
        open: &["id", "tenant_id", "day", "name", "leave_type_id", "created_by_sub", "created_at", "updated_at"],
        sensitive: &["working_ids"],
    },
    TableSpec {
        table: "company_assets",
        open: &["id", "tenant_id", "code", "kind", "name", "status", "created_at", "updated_at"],
        sensitive: &["serial"],
    },
    TableSpec {
        table: "dead_letter_actions",
        open: &["id", "tenant_id", "source", "item_id", "actor_sub", "created_at", "updated_at"],
        sensitive: &["reference", "reason"],
    },
    TableSpec {
        table: "departments",
        open: &[
            "id", "tenant_id", "code", "name", "parent_id", "archived_at", "created_at", "updated_at",
            "head_employee_id",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "document_templates",
        open: &["id", "tenant_id", "name", "kind", "created_at", "updated_at"],
        sensitive: &["body"],
    },
    TableSpec {
        table: "earned_wage_consents",
        open: &[
            "id", "tenant_id", "employee_id", "terms_version", "accepted_by_sub", "accepted_at", "created_at",
            "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "earned_wage_withdrawals",
        open: &[
            "id", "tenant_id", "employee_id", "period", "requested_on", "fee_bearer", "status", "repayment",
            "cutoff_id", "provider", "attempts", "terms_version", "requested_by_sub", "settled_at", "closed_at",
            "closed_by_sub", "created_at", "updated_at",
        ],
        sensitive: &["amount", "fee", "reference", "client_key", "provider_reference", "last_error", "note"],
    },
    TableSpec {
        table: "employee_access",
        open: &["id", "tenant_id", "employee_id", "status", "created_at", "updated_at", "sub"],
        sensitive: &["email", "message"],
    },
    TableSpec {
        table: "employee_assets",
        open: &[
            "id", "tenant_id", "employee_id", "kind", "name", "handed_over_on", "returned_on", "recorded_by_sub",
            "created_at", "updated_at", "company_asset_id",
        ],
        sensitive: &["serial", "condition", "return_condition"],
    },
    TableSpec {
        table: "employee_documents",
        open: &[
            "id", "tenant_id", "employee_id", "kind", "mime", "size", "expires_on", "uploaded_by_sub", "deleted_at",
            "created_at", "updated_at",
        ],
        sensitive: &["name", "sha256", "path"],
    },
    TableSpec {
        table: "employee_history",
        open: &[
            "id", "tenant_id", "employee_id", "effective_date", "source", "actor_sub", "created_at", "updated_at",
        ],
        sensitive: &["changes", "reason"],
    },
    TableSpec {
        table: "employee_identities",
        open: &["id", "tenant_id", "employee_id", "created_at", "updated_at"],
        sensitive: &["data", "nik_index"],
    },
    TableSpec {
        table: "employees",
        open: &[
            "id", "tenant_id", "employee_number", "full_name", "department", "position", "hire_date", "status",
            "user_id", "deleted_at", "created_at", "updated_at", "branch_id", "branch", "unlinked_user_id",
        ],
        sensitive: &["email", "phone", "birth_date", "gender", "address"],
    },
    TableSpec {
        table: "employment_changes",
        open: &[
            "id", "tenant_id", "employee_id", "employment_type", "position", "department", "contract_end",
            "effective_date", "recorded_by_sub", "applied_at", "cancelled_at", "created_at", "updated_at",
            "affects_salary", "document_id", "movement", "branch_id", "branch", "manager_id", "approval",
            "decided_by_sub", "decided_at", "never_started",
        ],
        sensitive: &["reason", "cancel_reason", "decision_note", "route_snapshot"],
    },
    TableSpec {
        table: "export_requests",
        open: &[
            "id", "tenant_id", "requested_by_sub", "format", "status_filter", "decision", "decided_by_sub",
            "expires_at", "created_at", "updated_at", "kind", "report_run_id", "classification", "max_downloads",
            "download_count", "revoked_at", "alerted_at",
        ],
        sensitive: &["purpose", "watermark"],
    },
    TableSpec {
        table: "holidays",
        open: &["id", "tenant_id", "day", "name", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "import_runs",
        open: &[
            "id", "tenant_id", "actor_sub", "outcome", "created", "updated", "error_count", "created_at",
            "updated_at",
        ],
        sensitive: &["file_name", "errors"],
    },
    TableSpec {
        table: "kiosk_devices",
        open: &[
            "id", "tenant_id", "site_id", "face_policy", "last_seen_at", "archived_at", "created_at", "updated_at",
        ],
        sensitive: &["name"],
    },
    TableSpec {
        table: "leave_ledgers",
        open: &[
            "id", "tenant_id", "employee_id", "leave_type_id", "kind", "half_days", "request_id", "recorded_by_sub",
            "created_at", "updated_at", "effective_on", "period",
        ],
        sensitive: &["note"],
    },
    TableSpec {
        table: "leave_requests",
        open: &[
            "id", "tenant_id", "employee_id", "leave_type_id", "starts_on", "ends_on", "half_days", "status",
            "requested_by_sub", "created_at", "updated_at", "paid", "has_balance", "portion",
        ],
        sensitive: &["reason", "attachment_name", "attachment_path"],
    },
    TableSpec {
        table: "leave_types",
        open: &[
            "id", "tenant_id", "name", "paid", "has_balance", "max_days", "default_days", "min_service_months",
            "needs_attachment", "employment_types", "archived_at", "created_at", "updated_at", "half_day", "accrual",
            "accrues_from", "carry_max", "carry_expiry_month", "carry_since",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "lms_assignment_rules",
        open: &["id", "tenant_id", "course_id", "kind", "joined_since", "created_by_sub", "created_at", "updated_at"],
        sensitive: &["value"],
    },
    TableSpec {
        table: "lms_certificates",
        open: &[
            "id", "tenant_id", "enrollment_id", "course_id", "version_id", "employee_id", "version_number",
            "issued_on", "expires_on", "renewed_on", "created_at", "updated_at",
        ],
        sensitive: &["serial", "employee_name", "employee_number", "course_title", "score"],
    },
    TableSpec {
        table: "lms_chapters",
        open: &["id", "tenant_id", "version_id", "position", "created_at", "updated_at"],
        sensitive: &["title"],
    },
    TableSpec {
        table: "lms_course_versions",
        open: &[
            "id", "tenant_id", "course_id", "number", "status", "published_on", "published_by_sub", "created_at",
            "updated_at",
        ],
        sensitive: &["title", "description"],
    },
    TableSpec {
        table: "lms_courses",
        open: &[
            "id", "tenant_id", "mandatory", "due_days", "archived", "published_version_id", "created_by_sub",
            "created_at", "updated_at", "certificate", "validity_months", "renew_days",
        ],
        sensitive: &["client_key"],
    },
    TableSpec {
        table: "lms_enrollments",
        open: &[
            "id", "tenant_id", "course_id", "version_id", "employee_id", "round", "source", "assigned_on", "due_on",
            "assigned_by_sub", "completed_on", "cancelled_on", "created_at", "updated_at", "extra_attempts",
            "reminded_on", "escalated_on", "moved_to_id",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "lms_lesson_progress",
        open: &[
            "id", "tenant_id", "enrollment_id", "lesson_id", "employee_id", "seconds", "last_beat_at", "opened_on",
            "completed_on", "created_at", "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "lms_lessons",
        open: &[
            "id", "tenant_id", "version_id", "chapter_id", "kind", "position", "file_mime", "file_size", "created_at",
            "updated_at",
        ],
        sensitive: &["title", "body", "url", "file_path", "file_name"],
    },
    TableSpec {
        table: "lms_questions",
        open: &["id", "tenant_id", "kind", "archived", "created_by_sub", "created_at", "updated_at"],
        sensitive: &["topic", "question", "options", "correct", "client_key"],
    },
    TableSpec {
        table: "lms_quiz_attempts",
        open: &[
            "id", "tenant_id", "enrollment_id", "employee_id", "version_id", "number", "status", "started_at",
            "deadline_at", "submitted_at", "question_count", "created_at", "updated_at",
        ],
        sensitive: &["presented", "answers", "correct_count", "passed"],
    },
    TableSpec {
        table: "lms_quiz_items",
        open: &["id", "tenant_id", "version_id", "question_id", "kind", "position", "created_at", "updated_at"],
        sensitive: &["question", "options", "correct"],
    },
    TableSpec {
        table: "lms_quizzes",
        open: &[
            "id", "tenant_id", "version_id", "pass_score", "time_limit_minutes", "max_attempts", "draw", "created_at",
            "updated_at",
        ],
        sensitive: &["question_ids"],
    },
    TableSpec {
        table: "machine_log_profiles",
        open: &["id", "tenant_id", "created_at", "updated_at"],
        sensitive: &["name", "mapping"],
    },
    TableSpec {
        table: "model_has_permissions",
        open: &["permission_id", "model_type", "model_id", "team_id"],
        sensitive: &[],
    },
    TableSpec {
        table: "model_has_roles",
        open: &["role_id", "model_type", "model_id", "team_id"],
        sensitive: &[],
    },
    TableSpec {
        table: "notification_deliveries",
        open: &[
            "id", "tenant_id", "notification_id", "channel", "status", "attempts", "next_attempt_at", "sent_at",
            "created_at", "updated_at",
        ],
        sensitive: &["last_error"],
    },
    TableSpec {
        table: "notification_preferences",
        open: &["id", "tenant_id", "user_sub", "email", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "notification_settings",
        open: &["id", "tenant_id", "created_at", "updated_at"],
        sensitive: &["email_kinds", "closing"],
    },
    TableSpec {
        table: "notification_templates",
        open: &["id", "tenant_id", "kind", "important", "created_at", "updated_at"],
        sensitive: &["subject", "intro"],
    },
    TableSpec {
        table: "notifications",
        open: &["id", "tenant_id", "user_sub", "read_at", "created_at", "updated_at"],
        sensitive: &["key", "title", "link"],
    },
    TableSpec {
        table: "offboarding_ticks",
        open: &["id", "tenant_id", "employee_id", "ticked_by_sub", "created_at", "updated_at"],
        sensitive: &["item", "ticked_by"],
    },
    TableSpec {
        table: "overtime_requests",
        open: &[
            "id", "tenant_id", "employee_id", "work_date", "start_minute", "end_minute", "status", "requested_by_sub",
            "created_at", "updated_at",
        ],
        sensitive: &["reason"],
    },
    TableSpec {
        table: "overtime_rules",
        open: &["id", "tenant_id", "exempt_from_level", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "payroll_cutoffs",
        open: &[
            "id", "tenant_id", "period", "version", "state", "from_date", "to_date", "prepared_by_sub", "prepared_at",
            "locked_by_sub", "locked_at", "reopened_by_sub", "created_at", "updated_at",
        ],
        sensitive: &["reopen_reason"],
    },
    TableSpec {
        table: "payroll_exceptions",
        open: &[
            "id", "tenant_id", "cutoff_id", "kind", "subject_id", "employee_id", "status", "resolved_by_sub",
            "resolved_at", "created_at", "updated_at",
        ],
        sensitive: &["amount", "note"],
    },
    TableSpec {
        table: "payroll_exports",
        open: &[
            "id", "tenant_id", "cutoff_id", "version", "contract", "created_by_sub", "acknowledged_by_sub",
            "acknowledged_at", "created_at", "updated_at",
        ],
        sensitive: &["idempotency_key", "checksum", "payload", "acknowledged_ref", "acknowledged_total"],
    },
    TableSpec {
        table: "payroll_settings",
        open: &["id", "tenant_id", "cutoff_day", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "payroll_slip_views",
        open: &["id", "tenant_id", "snapshot_id", "employee_id", "viewed_at", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "payroll_snapshot_lines",
        open: &[
            "id", "tenant_id", "snapshot_id", "employee_id", "component", "source_type", "source_id", "taxable",
            "created_at", "updated_at",
        ],
        sensitive: &["employee_number", "employee_name", "amount", "detail", "memo", "basis"],
    },
    TableSpec {
        table: "payroll_snapshots",
        open: &["id", "tenant_id", "cutoff_id", "version", "state", "rule_version", "created_at", "updated_at"],
        sensitive: &["total"],
    },
    TableSpec {
        table: "performance_action_items",
        open: &[
            "id", "tenant_id", "meeting_id", "owner_employee_id", "due_on", "status", "created_on", "done_on",
            "created_by_sub", "created_at", "updated_at",
        ],
        sensitive: &["title", "client_key"],
    },
    TableSpec {
        table: "performance_calibrations",
        open: &["id", "tenant_id", "cycle_id", "employee_id", "by_employee_id", "by_sub", "created_at", "updated_at"],
        sensitive: &["score_before", "score_after", "potential_before", "potential_after", "reason", "made_on"],
    },
    TableSpec {
        table: "performance_checkins",
        open: &[
            "id", "tenant_id", "cycle_id", "goal_id", "author_sub", "author_employee_id", "created_at", "updated_at",
        ],
        sensitive: &[
            "checked_on", "note", "recorded", "evidence_path", "evidence_name", "evidence_mime", "evidence_sha256",
            "client_key",
        ],
    },
    TableSpec {
        table: "performance_committee_members",
        open: &[
            "id", "tenant_id", "cycle_id", "employee_id", "member_sub", "all_departments", "created_at", "updated_at",
        ],
        sensitive: &["departments"],
    },
    TableSpec {
        table: "performance_competencies",
        open: &["id", "tenant_id", "archived_at", "created_by_sub", "created_at", "updated_at"],
        sensitive: &["name", "description", "levels"],
    },
    TableSpec {
        table: "performance_cycle_competencies",
        open: &["id", "tenant_id", "cycle_id", "competency_id", "target", "created_at", "updated_at"],
        sensitive: &["target_name", "name", "description", "levels"],
    },
    TableSpec {
        table: "performance_cycles",
        open: &[
            "id", "tenant_id", "starts_on", "ends_on", "join_until", "scope_kind", "cadence", "status", "opened_on",
            "started_on", "created_by_sub", "created_at", "updated_at", "review_opened_on",
        ],
        sensitive: &["name", "scope_names", "settings", "client_key"],
    },
    TableSpec {
        table: "performance_feedback",
        open: &[
            "id", "tenant_id", "recipient_employee_id", "recipient_sub", "visibility", "created_at", "updated_at",
        ],
        sensitive: &["author_employee_id", "author_sub", "body", "given_on", "client_key"],
    },
    TableSpec {
        table: "performance_goals",
        open: &[
            "id", "tenant_id", "cycle_id", "level", "department", "employee_id", "parent_id", "kind",
            "created_by_sub", "created_at", "updated_at",
        ],
        sensitive: &["title", "description", "weight", "client_key"],
    },
    TableSpec {
        table: "performance_measures",
        open: &["id", "tenant_id", "goal_id", "position", "direction", "actual_on", "created_at", "updated_at"],
        sensitive: &["title", "target", "unit", "actual"],
    },
    TableSpec {
        table: "performance_meetings",
        open: &[
            "id", "tenant_id", "manager_employee_id", "report_employee_id", "manager_sub", "report_sub",
            "scheduled_on", "scheduled_time", "status", "revision", "created_by_sub", "created_at", "updated_at",
        ],
        sensitive: &["agenda", "shared_notes", "client_key"],
    },
    TableSpec {
        table: "performance_participants",
        open: &[
            "id", "tenant_id", "cycle_id", "employee_id", "manager_employee_id", "department", "position", "branch",
            "plan_status", "plan_version", "submitted_on", "decided_on", "decided_by_sub", "created_at", "updated_at",
            "potential_by_sub", "asked_at_opening",
        ],
        sensitive: &["plan_note", "potential"],
    },
    TableSpec {
        table: "performance_peer_proposals",
        open: &[
            "id", "tenant_id", "cycle_id", "subject_employee_id", "peer_employee_id", "status", "decided_by_sub",
            "created_at", "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "performance_plan_reviews",
        open: &[
            "id", "tenant_id", "cycle_id", "employee_id", "action", "version", "actor_sub", "actor_employee_id",
            "created_at", "updated_at",
        ],
        sensitive: &["note", "snapshot"],
    },
    TableSpec {
        table: "performance_results",
        open: &[
            "id", "tenant_id", "cycle_id", "employee_id", "department", "plan_version", "revision", "published_on",
            "acknowledged_on", "created_at", "updated_at",
        ],
        sensitive: &[
            "kpi_score", "competency_score", "raw_score", "potential", "calibrated_score", "calibrated_potential",
            "sheet", "box_number", "response",
        ],
    },
    TableSpec {
        table: "performance_review_assignments",
        open: &[
            "id", "tenant_id", "cycle_id", "subject_employee_id", "reviewer_employee_id", "relation", "submitted",
            "drafted_by_sub",
        ],
        sensitive: &["answers"],
    },
    TableSpec {
        table: "permissions",
        open: &["id", "name", "guard_name", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "positions",
        open: &[
            "id", "tenant_id", "code", "title", "level", "department_id", "quota", "archived_at", "created_at",
            "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "profile_change_requests",
        open: &[
            "id", "tenant_id", "employee_id", "requested_by_sub", "state", "decided_by_sub", "decided_at",
            "created_at", "updated_at",
        ],
        sensitive: &["data", "evidence_path", "evidence_name", "evidence_mime", "note"],
    },
    TableSpec {
        table: "punches",
        open: &[
            "id", "tenant_id", "employee_id", "direction", "source", "received_at", "device_at", "work_date",
            "roster_entry_id", "site_id", "outside", "unscheduled", "low_accuracy", "mocked", "review",
            "reviewed_by_sub", "reviewed_at", "selfie_purged_at", "created_at", "updated_at", "on_network",
            "kiosk_id",
        ],
        sensitive: &[
            "latitude", "longitude", "accuracy_m", "distance_m", "reason", "review_note", "selfie_path", "client_key",
            "ip", "wifi_ssid", "wifi_bssid", "face_status", "face_similarity",
        ],
    },
    TableSpec {
        table: "reconciliation_issues",
        open: &[
            "id", "tenant_id", "source", "employee_number", "field", "owner_sub", "due_on", "resolved_by_sub",
            "resolved_at", "created_at", "updated_at",
        ],
        sensitive: &["hrms_value", "source_value", "resolution"],
    },
    TableSpec {
        table: "reconciliation_runs",
        open: &[
            "id", "tenant_id", "kind", "subscription_id", "window_from", "window_to", "operator_sub", "published",
            "received", "matched", "missing", "unknown", "duplicates", "orphans", "recreated", "redelivered",
            "redelivered_at", "created_at", "updated_at",
        ],
        sensitive: &["missing_ids", "unknown_ids", "redelivered_by"],
    },
    TableSpec {
        table: "reimbursement_categories",
        open: &[
            "id", "tenant_id", "name", "needs_receipt", "taxable", "min_service_months", "archived_at", "created_at",
            "updated_at",
        ],
        sensitive: &["per_claim", "per_month", "per_year"],
    },
    TableSpec {
        table: "reimbursement_claims",
        open: &[
            "id", "tenant_id", "employee_id", "category_id", "expense_date", "status", "requested_by_sub",
            "cutoff_id", "paid_at", "paid_by_sub", "created_at", "updated_at",
        ],
        sensitive: &[
            "amount", "description", "receipt_name", "receipt_path", "receipt_sha256", "paid_ref", "approved_amount",
            "approval_note",
        ],
    },
    TableSpec {
        table: "reimbursement_receipt_readings",
        open: &[
            "id", "tenant_id", "employee_id", "provider", "receipt_date", "confidence_bps", "claim_id", "created_at",
            "updated_at",
        ],
        sensitive: &["sha256", "merchant", "total"],
    },
    TableSpec {
        table: "reminders_sent",
        open: &["id", "tenant_id", "kind", "subject_id", "due_on", "step", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "reporting_lines",
        open: &[
            "id", "tenant_id", "employee_id", "manager_id", "kind", "effective_from", "effective_to",
            "recorded_by_sub", "approval", "decided_by_sub", "decided_at", "prorate", "created_at", "updated_at",
        ],
        sensitive: &["reason", "decision_note"],
    },
    TableSpec {
        table: "retention_rules",
        open: &["id", "tenant_id", "subject", "years", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "role_has_permissions",
        open: &["role_id", "permission_id"],
        sensitive: &[],
    },
    TableSpec {
        table: "roles",
        open: &["id", "name", "guard_name", "team_id", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "roster_entries",
        open: &[
            "id", "tenant_id", "employee_id", "work_date", "shift_id", "start_minute", "end_minute", "break_minutes",
            "tolerance_minutes", "alerted_at", "created_at", "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "salaries",
        open: &["id", "tenant_id", "employee_id", "recorded_by_sub", "created_at", "updated_at"],
        sensitive: &["effective_from", "basic", "fixed_allowance", "variable_allowance", "grade"],
    },
    TableSpec {
        table: "shift_swaps",
        open: &[
            "id", "tenant_id", "requester_id", "requester_entry_id", "requester_date", "colleague_id",
            "colleague_entry_id", "colleague_date", "status", "requested_by_sub", "decided_by_sub", "decided_at",
            "created_at", "updated_at",
        ],
        sensitive: &["reason", "decision_note"],
    },
    TableSpec {
        table: "shifts",
        open: &[
            "id", "tenant_id", "code", "name", "start_minute", "end_minute", "break_minutes", "tolerance_minutes",
            "archived_at", "created_at", "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "signature_events",
        open: &["id", "tenant_id", "provider", "created_at", "updated_at"],
        sensitive: &["event_id"],
    },
    TableSpec {
        table: "signature_requests",
        open: &[
            "id", "tenant_id", "employee_id", "kind", "state", "provider", "requested_by_sub", "hr_signed_at",
            "viewed_at", "signed_at", "declined_at", "document_id", "created_at", "updated_at",
        ],
        sensitive: &["title", "letter", "provider_reference", "hr_name", "signer_name", "decline_reason"],
    },
    TableSpec {
        table: "site_assignments",
        open: &[
            "id", "tenant_id", "employee_id", "site_id", "flexible", "starts_on", "ends_on", "created_at",
            "updated_at",
        ],
        sensitive: &[],
    },
    TableSpec {
        table: "statutory_exclusions",
        open: &["id", "tenant_id", "employee_id", "recorded_by_sub", "created_at", "updated_at"],
        sensitive: &["kind", "reason"],
    },
    TableSpec {
        table: "statutory_profiles",
        open: &["id", "tenant_id", "employee_id", "updated_by_sub", "created_at", "updated_at"],
        sensitive: &["tax_borne", "gross_up", "foreign_national", "tax_residency", "domestic_from", "domestic_until"],
    },
    TableSpec {
        table: "statutory_rates",
        open: &[
            "id", "tenant_id", "kind", "code", "effective_from", "verified", "created_by_sub", "created_at",
            "updated_at",
        ],
        sensitive: &["lower", "upper", "value", "source", "note"],
    },
    TableSpec {
        table: "statutory_settings",
        open: &["id", "tenant_id", "enabled", "risk_class", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "support_incidents",
        open: &[
            "id", "tenant_id", "kind", "severity", "reference_kind", "status", "opened_by_sub", "opened_at",
            "responded_at", "responded_by_sub", "mitigated_at", "mitigated_by_sub", "resolved_at", "resolved_by_sub",
            "created_at", "updated_at",
        ],
        sensitive: &["title", "reference", "auto_key", "mitigation", "resolution"],
    },
    TableSpec {
        table: "support_sla_targets",
        open: &["id", "tenant_id", "severity", "respond_minutes", "restore_minutes", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "tenant_settings",
        open: &["id", "tenant_id", "time_zone", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "thr_events",
        open: &["id", "tenant_id", "name", "holiday_on", "period", "created_by_sub", "created_at", "updated_at"],
        sensitive: &[],
    },
    TableSpec {
        table: "work_calendar_settings",
        open: &["id", "tenant_id", "week_days", "created_at", "updated_at"],
        sensitive: &[],
    },
];
