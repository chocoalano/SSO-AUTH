//! Requests for a second person's agreement to one named operation on one tenant with one set of
//! parameters, kept where nobody can rewrite them. Like the rest of the support record these carry
//! user ids with no foreign key, so that an account that is erased takes no history with it.
//!
//! A request only moves forward along the edges below. What was asked (the tenant, the operation, the
//! exact parameters and their hash) never changes, a decision is made once by someone other than the
//! requester, and the table itself refuses everything else: the application is only the first to say no.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("support_operation_approvals", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("requester_id");
            table.big_integer("approver_id").nullable();
            table.string("operation").length(64);
            table.json("params");
            table.string("params_sha256").length(64);
            table.string("ticket").length(120);
            table.text("reason");
            table.string("risk").length(8);
            table.string("status").length(16);
            table.text("decision_note").nullable();
            table.timestamp("expires_at");
            table.timestamp("decided_at").nullable();
            table.timestamp("used_at").nullable();
            table.timestamp("created_at").use_current();

            table.index(["tenant_id", "id"]);
            table.index(["requester_id", "id"]);
            table.index(["status", "id"]);
        })
        .await?;

    tx.query(
        "ALTER TABLE support_operation_approvals
            ADD CONSTRAINT support_approvals_operation_named CHECK (operation ~ '^[a-z_]+(\\.[a-z_]+)*$'),
            ADD CONSTRAINT support_approvals_hash_shaped CHECK (params_sha256 ~ '^[0-9a-f]{64}$'),
            ADD CONSTRAINT support_approvals_ticket_present CHECK (length(btrim(ticket)) > 0),
            ADD CONSTRAINT support_approvals_reason_long_enough CHECK (length(btrim(reason)) >= 20 AND length(reason) <= 1000),
            ADD CONSTRAINT support_approvals_risk_known CHECK (risk IN ('low', 'medium', 'high')),
            ADD CONSTRAINT support_approvals_status_known CHECK (status IN (
                'pending', 'approved', 'rejected', 'cancelled', 'expired', 'used')),
            -- Four hours are asked for; a day is the widest the clocks of two servers could explain.
            ADD CONSTRAINT support_approvals_expires_soon CHECK (
                expires_at > created_at AND expires_at <= created_at + interval '1 day'),
            -- The person who decides is never the person who asked.
            ADD CONSTRAINT support_approvals_two_people CHECK (approver_id IS DISTINCT FROM requester_id),
            ADD CONSTRAINT support_approvals_decision_needs_a_decider CHECK (
                (approver_id IS NULL) = (decided_at IS NULL)),
            ADD CONSTRAINT support_approvals_decided_has_a_decider CHECK (
                status NOT IN ('approved', 'rejected', 'used') OR approver_id IS NOT NULL),
            ADD CONSTRAINT support_approvals_rejection_has_a_reason CHECK (
                (status = 'rejected') = (decision_note IS NOT NULL AND length(btrim(decision_note)) > 0)
                OR (status <> 'rejected' AND decision_note IS NULL)),
            ADD CONSTRAINT support_approvals_used_says_when CHECK ((status = 'used') = (used_at IS NOT NULL));",
    )
    .unprepared()
    .await?;

    tx.query(
        "CREATE FUNCTION guard_support_approval_insert() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF NEW.status <> 'pending'
               OR NEW.approver_id IS NOT NULL OR NEW.decided_at IS NOT NULL
               OR NEW.decision_note IS NOT NULL OR NEW.used_at IS NOT NULL THEN
                RAISE EXCEPTION 'a support approval starts as a pending request, with nothing decided';
            END IF;

            RETURN NEW;
        END
        $$;

        -- The same moves as `ApprovalStatus::can_move_to`, which the application checks first.
        CREATE FUNCTION guard_support_approval_update() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE
            movable text[] := ARRAY['status', 'approver_id', 'decision_note', 'decided_at', 'used_at'];
            allowed boolean;
        BEGIN
            IF (to_jsonb(NEW) - movable) IS DISTINCT FROM (to_jsonb(OLD) - movable) THEN
                RAISE EXCEPTION 'a support approval keeps what was asked';
            END IF;
            IF NEW.status = OLD.status THEN
                RAISE EXCEPTION 'a support approval only changes by moving to its next status';
            END IF;

            allowed := CASE OLD.status
                WHEN 'pending' THEN NEW.status IN ('approved', 'rejected', 'cancelled', 'expired')
                WHEN 'approved' THEN NEW.status IN ('used', 'cancelled', 'expired')
                ELSE false
            END;
            IF NOT allowed THEN
                RAISE EXCEPTION 'a support approval cannot move from % to %', OLD.status, NEW.status;
            END IF;

            IF (NEW.approver_id, NEW.decided_at, NEW.decision_note)
               IS DISTINCT FROM (OLD.approver_id, OLD.decided_at, OLD.decision_note)
               AND NOT (OLD.status = 'pending' AND NEW.status IN ('approved', 'rejected')) THEN
                RAISE EXCEPTION 'a decision is only made on a pending support approval';
            END IF;
            IF NEW.used_at IS DISTINCT FROM OLD.used_at
               AND NOT (OLD.status = 'approved' AND NEW.status = 'used') THEN
                RAISE EXCEPTION 'only an approved support approval is used';
            END IF;

            RETURN NEW;
        END
        $$;

        CREATE TRIGGER support_approvals_start_pending BEFORE INSERT ON support_operation_approvals
            FOR EACH ROW EXECUTE FUNCTION guard_support_approval_insert();
        CREATE TRIGGER support_approvals_move_forward BEFORE UPDATE ON support_operation_approvals
            FOR EACH ROW EXECUTE FUNCTION guard_support_approval_update();
        CREATE TRIGGER support_approvals_no_delete BEFORE DELETE ON support_operation_approvals
            FOR EACH ROW EXECUTE FUNCTION refuse_support_log_change();
        CREATE TRIGGER support_approvals_no_truncate BEFORE TRUNCATE ON support_operation_approvals
            FOR EACH STATEMENT EXECUTE FUNCTION refuse_support_log_change();",
    )
    .unprepared()
    .await?;

    Ok(())
}
