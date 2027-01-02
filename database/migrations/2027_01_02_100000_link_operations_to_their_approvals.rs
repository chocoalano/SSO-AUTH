//! An operation that names an approval names one that exists. Until now `approval_id` was a number
//! the application wrote, and nothing but the application said there was a request behind it.
//!
//! Rows written before this may name a request that is not there; the support record has never been
//! rewritten, so none is changed to make the key fit. The key is then left `NOT VALID`: it holds for
//! every row written from now on, and the rows before it are reported. Once they are looked into,
//! `ALTER TABLE support_operations VALIDATE CONSTRAINT support_operations_approval_exists` finishes it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE support_operations
            ADD CONSTRAINT support_operations_approval_exists
            FOREIGN KEY (approval_id) REFERENCES support_operation_approvals (id) NOT VALID;

        DO $$
        DECLARE
            orphans bigint;
        BEGIN
            SELECT count(*) INTO orphans FROM support_operations
            WHERE approval_id IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM support_operation_approvals WHERE id = support_operations.approval_id);

            IF orphans = 0 THEN
                ALTER TABLE support_operations VALIDATE CONSTRAINT support_operations_approval_exists;
            ELSE
                RAISE WARNING '% rows of support_operations name an approval that does not exist; support_operations_approval_exists stays NOT VALID for them', orphans;
            END IF;
        END
        $$;",
    )
    .unprepared()
    .await?;

    Ok(())
}
