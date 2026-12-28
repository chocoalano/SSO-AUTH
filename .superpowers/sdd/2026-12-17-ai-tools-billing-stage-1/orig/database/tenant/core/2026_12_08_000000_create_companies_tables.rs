//! A tenant database's `core` schema: what every application of the tenant shares.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("companies", |table| {
            table.id();
            table.string("code").length(16).unique();
            table.string("name");
            table.timestamp("archived_at").nullable();
            table.timestamp("created_at");
            table.timestamp("updated_at");
        })
        .await?;

    tx.schema()
        .create("branches", |table| {
            table.id();
            table.foreign_id("company_id").constrained();
            table.string("name");
            table.timestamp("created_at");
            table.timestamp("updated_at");

            table.index("company_id");
        })
        .await
}
