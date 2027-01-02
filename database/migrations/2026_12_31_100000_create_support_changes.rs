//! Changes to a tenant's data that support staff propose and a second person decides about, kept
//! where nobody can rewrite them. Like the rest of the support record these carry user ids with
//! no foreign key, so that an account that is erased takes no history with it.
//!
//! A change only moves forward along the edges below. The table itself refuses everything else, the
//! application being only the first to say no: what was proposed never changes, the preview
//! cannot be swapped once it has been made, and a decision comes from someone other than the
//! proposer.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("support_change_requests", |table| {
            table.id();
            table.foreign_id("session_id").references("support_sessions");
            table.big_integer("proposer_id");
            table.big_integer("approver_id").nullable();
            table.text("sql");
            table.string("kind").length(8);
            table.string("table_name").length(63);
            table.integer("rows_planned").nullable();
            table.string("preview_hash").length(64).nullable();
            table.boolean("needs_admin").default(false);
            table.string("status").length(16);
            table.text("failure").nullable();
            table.text("decision_note").nullable();
            table.timestamp("expires_at");
            table.timestamp("decided_at").nullable();
            table.timestamp("executed_at").nullable();
            table.timestamp("created_at").use_current();

            table.index(["session_id", "id"]);
            table.index(["status", "id"]);
            table.index(["proposer_id", "id"]);
        })
        .await?;

    tx.query(
        "ALTER TABLE support_change_requests
            ADD CONSTRAINT support_changes_sql_present CHECK (length(btrim(sql)) > 0 AND length(sql) <= 8000),
            ADD CONSTRAINT support_changes_kind_known CHECK (kind IN ('insert', 'update', 'delete')),
            ADD CONSTRAINT support_changes_table_named CHECK (table_name ~ '^[a-z_][a-z0-9_]*$'),
            ADD CONSTRAINT support_changes_status_known CHECK (status IN (
                'proposed', 'previewing', 'previewed', 'approved', 'rejected',
                'executing', 'executed', 'failed', 'expired', 'cancelled')),
            ADD CONSTRAINT support_changes_expires_after_creation CHECK (expires_at > created_at),
            ADD CONSTRAINT support_changes_rows_not_negative CHECK (rows_planned IS NULL OR rows_planned >= 0),
            ADD CONSTRAINT support_changes_hash_shaped CHECK (preview_hash IS NULL OR preview_hash ~ '^[0-9a-f]{64}$'),
            -- The person who decides is never the person who proposed.
            ADD CONSTRAINT support_changes_two_people CHECK (approver_id IS DISTINCT FROM proposer_id),
            ADD CONSTRAINT support_changes_previewed_has_a_preview CHECK (
                status NOT IN ('previewed', 'approved', 'executing', 'executed')
                OR (preview_hash IS NOT NULL AND rows_planned IS NOT NULL)),
            ADD CONSTRAINT support_changes_decided_has_a_decider CHECK (
                status NOT IN ('approved', 'rejected', 'executing', 'executed')
                OR (approver_id IS NOT NULL AND decided_at IS NOT NULL)),
            ADD CONSTRAINT support_changes_decision_needs_a_decider CHECK (
                (approver_id IS NULL) = (decided_at IS NULL)),
            ADD CONSTRAINT support_changes_rejection_has_a_reason CHECK (
                (status = 'rejected') = (decision_note IS NOT NULL AND length(btrim(decision_note)) > 0)
                OR (status <> 'rejected' AND decision_note IS NULL)),
            ADD CONSTRAINT support_changes_failed_says_why CHECK (
                (status = 'failed') = (failure IS NOT NULL AND length(btrim(failure)) > 0)
                OR (status <> 'failed' AND failure IS NULL)),
            ADD CONSTRAINT support_changes_executed_says_when CHECK ((status = 'executed') = (executed_at IS NOT NULL));

        ALTER TABLE support_statements ADD COLUMN change_request_id bigint REFERENCES support_change_requests (id);
        ALTER TABLE support_events ADD COLUMN change_request_id bigint REFERENCES support_change_requests (id);
        CREATE INDEX support_events_change_request_id_index ON support_events (change_request_id, id)
            WHERE change_request_id IS NOT NULL;

        ALTER TABLE support_events DROP CONSTRAINT support_events_kind_known;
        ALTER TABLE support_events ADD CONSTRAINT support_events_kind_known CHECK (kind IN (
            'opened', 'closed', 'expired', 'unmasked',
            'change_proposed', 'change_previewed', 'change_approved', 'change_rejected',
            'change_cancelled', 'change_committed', 'change_failed'));",
    )
    .unprepared()
    .await?;

    tx.query(
        "CREATE FUNCTION guard_support_change_insert() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF NEW.status <> 'proposed'
               OR NEW.approver_id IS NOT NULL OR NEW.decided_at IS NOT NULL OR NEW.decision_note IS NOT NULL
               OR NEW.rows_planned IS NOT NULL OR NEW.preview_hash IS NOT NULL OR NEW.needs_admin
               OR NEW.failure IS NOT NULL OR NEW.executed_at IS NOT NULL THEN
                RAISE EXCEPTION 'a support change starts as a proposal, with nothing decided';
            END IF;

            RETURN NEW;
        END
        $$;

        -- The same moves as `ChangeStatus::can_move_to`, which the application checks first.
        CREATE FUNCTION guard_support_change_update() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE
            movable text[] := ARRAY['status', 'approver_id', 'rows_planned', 'preview_hash', 'needs_admin',
                                    'failure', 'decision_note', 'decided_at', 'executed_at'];
            allowed boolean;
        BEGIN
            IF (to_jsonb(NEW) - movable) IS DISTINCT FROM (to_jsonb(OLD) - movable) THEN
                RAISE EXCEPTION 'a support change keeps what was proposed';
            END IF;
            IF NEW.status = OLD.status THEN
                RAISE EXCEPTION 'a support change only changes by moving to its next status';
            END IF;

            allowed := CASE OLD.status
                WHEN 'proposed' THEN NEW.status IN ('previewing', 'failed', 'expired', 'cancelled')
                WHEN 'previewing' THEN NEW.status IN ('previewed', 'failed', 'expired', 'cancelled')
                WHEN 'previewed' THEN NEW.status IN ('approved', 'rejected', 'failed', 'expired', 'cancelled')
                WHEN 'approved' THEN NEW.status IN ('executing', 'failed', 'expired', 'cancelled')
                WHEN 'executing' THEN NEW.status IN ('executed', 'failed')
                ELSE false
            END;
            IF NOT allowed THEN
                RAISE EXCEPTION 'a support change cannot move from % to %', OLD.status, NEW.status;
            END IF;

            IF OLD.status NOT IN ('proposed', 'previewing')
               AND (NEW.rows_planned, NEW.preview_hash, NEW.needs_admin)
                   IS DISTINCT FROM (OLD.rows_planned, OLD.preview_hash, OLD.needs_admin) THEN
                RAISE EXCEPTION 'the preview of a support change cannot change after it was made';
            END IF;
            IF (NEW.approver_id, NEW.decided_at, NEW.decision_note)
               IS DISTINCT FROM (OLD.approver_id, OLD.decided_at, OLD.decision_note)
               AND NOT (OLD.status = 'previewed' AND NEW.status IN ('approved', 'rejected')) THEN
                RAISE EXCEPTION 'a decision is only made on a previewed support change';
            END IF;
            IF NEW.failure IS DISTINCT FROM OLD.failure AND NEW.status <> 'failed' THEN
                RAISE EXCEPTION 'only a failed change has a failure';
            END IF;

            RETURN NEW;
        END
        $$;

        CREATE TRIGGER support_changes_start_as_proposals BEFORE INSERT ON support_change_requests
            FOR EACH ROW EXECUTE FUNCTION guard_support_change_insert();
        CREATE TRIGGER support_changes_move_forward BEFORE UPDATE ON support_change_requests
            FOR EACH ROW EXECUTE FUNCTION guard_support_change_update();
        CREATE TRIGGER support_changes_no_delete BEFORE DELETE ON support_change_requests
            FOR EACH ROW EXECUTE FUNCTION refuse_support_log_change();
        CREATE TRIGGER support_changes_no_truncate BEFORE TRUNCATE ON support_change_requests
            FOR EACH STATEMENT EXECUTE FUNCTION refuse_support_log_change();",
    )
    .unprepared()
    .await?;

    Ok(())
}
