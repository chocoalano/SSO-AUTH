//! What support staff did in a tenant's database, kept where the people who did it can't rewrite
//! it. The application's own role owns these tables and could be talked into anything, so the
//! refusals are the tables' own triggers, and the rest are constraints.
//!
//! Rows carry the ids of users and tenants without a foreign key, like `audit_events`: the record
//! outlives an account that is erased. The schema builder has neither triggers nor functions.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            // Set only from the terminal, like `superadmin_at`.
            table.string("support_role").length(16).nullable();
        })
        .await?;

    tx.schema()
        .create("support_sessions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("operator_id");
            table.string("ticket").length(120);
            table.text("reason");
            table.string("mode").length(8);
            table.timestamp("opened_at").use_current();
            table.timestamp("expires_at");
            table.timestamp("closed_at").nullable();
            table.string("closed_by").length(16).nullable();

            table.index(["tenant_id", "id"]);
            table.index(["operator_id", "id"]);
            table.index(["closed_at", "expires_at"]);
        })
        .await?;

    tx.schema()
        .create("support_statements", |table| {
            table.id();
            table.foreign_id("session_id").references("support_sessions");
            table.text("sql");
            table.string("status").length(16);
            table.text("refusal").nullable();
            table.integer("row_count").nullable();
            table.boolean("truncated").default(false);
            table.json("columns").nullable();
            table.integer("duration_ms").nullable();
            table.text("error").nullable();
            table.timestamp("created_at").use_current();
            table.timestamp("finished_at").nullable();

            table.index(["session_id", "id"]);
        })
        .await?;

    tx.schema()
        .create("support_events", |table| {
            table.id();
            table.foreign_id("session_id").references("support_sessions");
            table.string("kind").length(16);
            table.text("detail").nullable();
            table.timestamp("created_at").use_current();

            table.index(["session_id", "id"]);
        })
        .await?;

    tx.query(
        "ALTER TABLE users ADD CONSTRAINT users_support_role_known
            CHECK (support_role IN ('operator', 'approver', 'admin'));

        ALTER TABLE support_sessions
            ADD CONSTRAINT support_sessions_ticket_present CHECK (length(btrim(ticket)) > 0),
            ADD CONSTRAINT support_sessions_reason_present CHECK (length(btrim(reason)) > 0),
            ADD CONSTRAINT support_sessions_mode_known CHECK (mode IN ('ro', 'pii')),
            ADD CONSTRAINT support_sessions_expires_after_opening CHECK (expires_at > opened_at),
            ADD CONSTRAINT support_sessions_closed_by_known CHECK (closed_by IN ('operator', 'expiry', 'admin')),
            ADD CONSTRAINT support_sessions_closed_together CHECK ((closed_at IS NULL) = (closed_by IS NULL));

        ALTER TABLE support_statements
            ADD CONSTRAINT support_statements_sql_present CHECK (length(btrim(sql)) > 0),
            ADD CONSTRAINT support_statements_status_known
                CHECK (status IN ('queued', 'running', 'done', 'error', 'refused')),
            ADD CONSTRAINT support_statements_finished_together
                CHECK ((status IN ('done', 'error', 'refused')) = (finished_at IS NOT NULL)),
            ADD CONSTRAINT support_statements_refusal_only_when_refused CHECK (refusal IS NULL OR status = 'refused'),
            ADD CONSTRAINT support_statements_counts_not_negative
                CHECK (coalesce(row_count, 0) >= 0 AND coalesce(duration_ms, 0) >= 0);

        ALTER TABLE support_events
            ADD CONSTRAINT support_events_kind_known CHECK (kind IN ('opened', 'closed', 'expired', 'unmasked'));",
    )
    .unprepared()
    .await?;

    tx.query(
        "CREATE FUNCTION refuse_support_log_change() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            RAISE EXCEPTION '% is append-only', TG_TABLE_NAME;
        END
        $$;

        -- A session changes once, to say it ended and how.
        CREATE FUNCTION guard_support_session_change() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF OLD.closed_at IS NOT NULL OR OLD.closed_by IS NOT NULL THEN
                RAISE EXCEPTION 'a closed support session cannot change';
            END IF;
            IF NEW.closed_at IS NULL OR NEW.closed_by IS NULL THEN
                RAISE EXCEPTION 'a support session can only change by closing';
            END IF;
            IF (to_jsonb(NEW) - 'closed_at' - 'closed_by') IS DISTINCT FROM (to_jsonb(OLD) - 'closed_at' - 'closed_by') THEN
                RAISE EXCEPTION 'closing a support session changes nothing else of it';
            END IF;

            RETURN NEW;
        END
        $$;

        -- What was asked stays as asked. Only how it went is written afterwards, once.
        CREATE FUNCTION guard_support_statement_change() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF OLD.finished_at IS NOT NULL THEN
                RAISE EXCEPTION 'a finished support statement cannot change';
            END IF;
            IF (to_jsonb(NEW) - 'status' - 'refusal' - 'row_count' - 'truncated' - 'columns' - 'duration_ms' - 'error' - 'finished_at')
               IS DISTINCT FROM
               (to_jsonb(OLD) - 'status' - 'refusal' - 'row_count' - 'truncated' - 'columns' - 'duration_ms' - 'error' - 'finished_at') THEN
                RAISE EXCEPTION 'a support statement keeps what was asked';
            END IF;
            IF OLD.status = 'running' AND NEW.status = 'queued' THEN
                RAISE EXCEPTION 'a support statement that started cannot be queued again';
            END IF;

            RETURN NEW;
        END
        $$;

        CREATE TRIGGER support_events_append_only BEFORE UPDATE OR DELETE ON support_events
            FOR EACH ROW EXECUTE FUNCTION refuse_support_log_change();
        CREATE TRIGGER support_events_no_truncate BEFORE TRUNCATE ON support_events
            FOR EACH STATEMENT EXECUTE FUNCTION refuse_support_log_change();

        CREATE TRIGGER support_sessions_no_delete BEFORE DELETE ON support_sessions
            FOR EACH ROW EXECUTE FUNCTION refuse_support_log_change();
        CREATE TRIGGER support_sessions_no_truncate BEFORE TRUNCATE ON support_sessions
            FOR EACH STATEMENT EXECUTE FUNCTION refuse_support_log_change();
        CREATE TRIGGER support_sessions_close_once BEFORE UPDATE ON support_sessions
            FOR EACH ROW EXECUTE FUNCTION guard_support_session_change();

        CREATE TRIGGER support_statements_no_delete BEFORE DELETE ON support_statements
            FOR EACH ROW EXECUTE FUNCTION refuse_support_log_change();
        CREATE TRIGGER support_statements_no_truncate BEFORE TRUNCATE ON support_statements
            FOR EACH STATEMENT EXECUTE FUNCTION refuse_support_log_change();
        CREATE TRIGGER support_statements_finish_once BEFORE UPDATE ON support_statements
            FOR EACH ROW EXECUTE FUNCTION guard_support_statement_change();",
    )
    .unprepared()
    .await?;

    Ok(())
}
