use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("app_prices", |table| {
            table.id();
            table.string("app_code").length(16).unique();
            table.big_integer("monthly_amount");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("subscriptions", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.string("app_code").length(16);
            table.timestamp("ends_at");
            table.timestamps();

            table.unique(["tenant_id", "app_code"]);
        })
        .await?;

    tx.schema()
        .create("invoices", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.string("number").length(50).unique();
            table.string("status").length(16);
            // The application to switch on once paid; empty for a renewal.
            table.string("app_code").length(16).nullable();
            table.big_integer("months");
            table.big_integer("amount");
            table.string("redirect_url").length(1024).nullable();
            table.string("payment_type").nullable();
            table.timestamp("paid_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "status"]);
        })
        .await?;

    tx.schema()
        .create("invoice_lines", |table| {
            table.id();
            table.foreign_id("invoice_id").constrained().cascade_on_delete();
            table.string("app_code").length(16);
            table.big_integer("monthly_amount");
            table.timestamps();
        })
        .await
}
