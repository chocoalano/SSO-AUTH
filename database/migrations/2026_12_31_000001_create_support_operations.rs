//! The platform's record of the named operations it ordered a tenant's application to carry out,
//! kept where nobody can rewrite it. Like the rest of the support record these carry ids with no
//! foreign key, so that an account that is erased takes no history with it.
//!
//! A row is written when the order is signed and finished once, with how it went. What was ordered
//! never changes, and no row holds a token: the `jti` is only its name.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("support_operations", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("operator_id");
            table.string("operation").length(64);
            table.json("params");
            table.string("params_sha256").length(64);
            table.string("ticket").length(120);
            table.text("reason");
            table.string("risk").length(8);
            table.big_integer("approval_id").nullable();
            table.big_integer("approver_id").nullable();
            table.string("jti").length(64).unique();
            table.timestamp("expires_at");
            table.string("status").length(16);
            table.integer("http_status").nullable();
            table.string("outcome_code").length(64).nullable();
            table.string("outcome_message").length(255).nullable();
            table.timestamp("created_at").use_current();
            table.timestamp("finished_at").nullable();

            table.index(["tenant_id", "id"]);
            table.index(["operator_id", "id"]);
            table.index(["status", "id"]);
        })
        .await?;

    tx.query(
        "ALTER TABLE support_operations
            ADD CONSTRAINT support_operations_operation_named CHECK (operation ~ '^[a-z_]+(\\.[a-z_]+)*$'),
            ADD CONSTRAINT support_operations_hash_shaped CHECK (params_sha256 ~ '^[0-9a-f]{64}$'),
            ADD CONSTRAINT support_operations_ticket_present CHECK (length(btrim(ticket)) > 0),
            ADD CONSTRAINT support_operations_reason_long_enough CHECK (length(btrim(reason)) >= 20 AND length(reason) <= 1000),
            ADD CONSTRAINT support_operations_risk_known CHECK (risk IN ('low', 'medium', 'high')),
            -- The token lives minutes. An hour is the widest the clocks of two servers could explain.
            ADD CONSTRAINT support_operations_expires_soon CHECK (
                expires_at > created_at AND expires_at <= created_at + interval '1 hour'),
            ADD CONSTRAINT support_operations_status_known CHECK (status IN (
                'issued', 'succeeded', 'refused', 'failed', 'unknown')),
            ADD CONSTRAINT support_operations_finished_together CHECK (
                (status = 'issued') = (finished_at IS NULL)),
            ADD CONSTRAINT support_operations_issued_has_no_outcome CHECK (
                status <> 'issued'
                OR (http_status IS NULL AND outcome_code IS NULL AND outcome_message IS NULL)),
            ADD CONSTRAINT support_operations_http_status_is_one CHECK (
                http_status IS NULL OR http_status BETWEEN 100 AND 599),
            -- An approval names who gave it, and it is never the person who asked.
            ADD CONSTRAINT support_operations_approval_has_an_approver CHECK (
                (approval_id IS NULL) = (approver_id IS NULL)),
            ADD CONSTRAINT support_operations_two_people CHECK (approver_id IS DISTINCT FROM operator_id);

        -- One approval backs one operation, however many rows carry none.
        CREATE UNIQUE INDEX support_operations_approval_id_unique ON support_operations (approval_id)
            WHERE approval_id IS NOT NULL;",
    )
    .unprepared()
    .await?;

    tx.query(
        "CREATE FUNCTION guard_support_operation_insert() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF NEW.status <> 'issued' OR NEW.finished_at IS NOT NULL THEN
                RAISE EXCEPTION 'a support operation starts as an order, with nothing finished';
            END IF;

            RETURN NEW;
        END
        $$;

        -- What was ordered stays as ordered. Only how it went is written afterwards, once.
        CREATE FUNCTION guard_support_operation_change() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE
            finished text[] := ARRAY['status', 'http_status', 'outcome_code', 'outcome_message', 'finished_at'];
        BEGIN
            IF OLD.finished_at IS NOT NULL OR OLD.status <> 'issued' THEN
                RAISE EXCEPTION 'a finished support operation cannot change';
            END IF;
            IF (to_jsonb(NEW) - finished) IS DISTINCT FROM (to_jsonb(OLD) - finished) THEN
                RAISE EXCEPTION 'a support operation keeps what was ordered';
            END IF;
            IF NEW.status = OLD.status THEN
                RAISE EXCEPTION 'a support operation only changes by finishing';
            END IF;

            RETURN NEW;
        END
        $$;

        CREATE TRIGGER support_operations_start_as_orders BEFORE INSERT ON support_operations
            FOR EACH ROW EXECUTE FUNCTION guard_support_operation_insert();
        CREATE TRIGGER support_operations_finish_once BEFORE UPDATE ON support_operations
            FOR EACH ROW EXECUTE FUNCTION guard_support_operation_change();
        CREATE TRIGGER support_operations_no_delete BEFORE DELETE ON support_operations
            FOR EACH ROW EXECUTE FUNCTION refuse_support_log_change();
        CREATE TRIGGER support_operations_no_truncate BEFORE TRUNCATE ON support_operations
            FOR EACH STATEMENT EXECUTE FUNCTION refuse_support_log_change();",
    )
    .unprepared()
    .await?;

    Ok(())
}
