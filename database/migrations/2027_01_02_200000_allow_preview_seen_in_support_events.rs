//! The platform's support log can say that someone other than the proposer read what a change would
//! do. The list of kinds it accepts is a check on the column, so the new kind is added to it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE support_events DROP CONSTRAINT support_events_kind_known;
        ALTER TABLE support_events ADD CONSTRAINT support_events_kind_known CHECK (kind IN (
            'opened', 'closed', 'expired', 'unmasked',
            'change_proposed', 'change_previewed', 'change_approved', 'change_rejected',
            'change_cancelled', 'change_committed', 'change_failed', 'preview_seen'));",
    )
    .unprepared()
    .await?;

    Ok(())
}
