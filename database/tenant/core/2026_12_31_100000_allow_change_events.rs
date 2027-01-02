//! The tenant's own support log learns two more words: a change was carried out in the tenant's
//! data, and one that was approved was not. Like the first, they are written only by the function
//! that signs each entry with the login that wrote it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE core.support_events DROP CONSTRAINT support_events_kind_known;
        ALTER TABLE core.support_events ADD CONSTRAINT support_events_kind_known
            CHECK (kind IN ('opened', 'closed', 'expired', 'unmasked', 'change_committed', 'change_failed'));",
    )
    .unprepared()
    .await?;

    Ok(())
}
