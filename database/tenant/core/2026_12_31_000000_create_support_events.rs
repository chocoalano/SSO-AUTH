//! What the platform's support staff did in this tenant's database, written by the platform's
//! support executor and nobody else. It sits in `core` because no application's schema is the
//! right owner of a record about every application.
//!
//! Nobody is granted the table itself: the runtime roles may not touch it, and the support roles
//! reach it only through `record_support_event`, which writes one row of a known kind. Each
//! tenant's roles have names the migration can't know, so who may run the function is decided when
//! support is provisioned, never here.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("support_events", |table| {
            table.id();
            table.string("session_id").length(64);
            table.string("kind").length(16);
            table.text("detail").nullable();
            table.string("recorded_by").length(63).default(laravel::db::raw!("session_user"));
            table.timestamp("created_at").use_current();

            table.index(["session_id", "id"]);
        })
        .await?;

    // The schema builder has neither functions, triggers nor privileges. The roles of the runtime
    // that already exist were given this table by default privileges the moment it was made, and
    // the refusal that follows is the table's own.
    tx.query(
        "ALTER TABLE core.support_events
            ADD CONSTRAINT support_events_session_present CHECK (length(btrim(session_id)) > 0),
            ADD CONSTRAINT support_events_kind_known CHECK (kind IN ('opened', 'closed', 'expired', 'unmasked')),
            ADD CONSTRAINT support_events_detail_short CHECK (length(detail) <= 2000);

        CREATE FUNCTION core.refuse_support_event_change() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            RAISE EXCEPTION 'support_events is append-only';
        END
        $$;
        CREATE TRIGGER support_events_append_only BEFORE UPDATE OR DELETE ON core.support_events
            FOR EACH ROW EXECUTE FUNCTION core.refuse_support_event_change();
        CREATE TRIGGER support_events_no_truncate BEFORE TRUNCATE ON core.support_events
            FOR EACH STATEMENT EXECUTE FUNCTION core.refuse_support_event_change();

        CREATE FUNCTION core.record_support_event(session text, kind text, detail text) RETURNS void
            LANGUAGE sql SECURITY DEFINER SET search_path = core, pg_catalog, pg_temp
            AS $$ INSERT INTO core.support_events (session_id, kind, detail) VALUES ($1, $2, $3) $$;
        REVOKE ALL ON FUNCTION core.record_support_event(text, text, text) FROM PUBLIC;

        DO $$
        DECLARE
            granted record;
        BEGIN
            FOR granted IN
                SELECT DISTINCT pg_get_userbyid(acl.grantee) AS name
                FROM pg_class, aclexplode(relacl) AS acl
                WHERE pg_class.oid IN ('core.support_events'::regclass, 'core.support_events_id_seq'::regclass)
                AND acl.grantee <> 0 AND acl.grantee <> pg_class.relowner
            LOOP
                EXECUTE format('REVOKE ALL ON core.support_events, core.support_events_id_seq FROM %I', granted.name);
            END LOOP;
        END
        $$;",
    )
    .unprepared()
    .await?;

    Ok(())
}
