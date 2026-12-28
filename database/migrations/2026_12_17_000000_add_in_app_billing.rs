use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("oauth_clients", |table| {
            // The application shows the tenant's billing itself.
            table.boolean("billing_page").default(false);
        })
        .await?;

    tx.schema()
        .alter("app_prices", |table| {
            table.big_integer("monthly_credits").nullable();
        })
        .await?;

    tx.schema()
        .alter("invoice_lines", |table| {
            table.big_integer("monthly_credits").nullable();
        })
        .await?;

    tx.schema()
        .alter("invoices", |table| {
            table.string("return_url").length(1024).nullable();
        })
        .await?;

    tx.schema()
        .alter("subscriptions", |table| {
            // Where the monthly quota windows are counted from.
            table.timestamp("anchored_at").nullable();
        })
        .await?;

    tx.schema()
        .create("subscription_periods", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.string("app_code").length(16);
            table.timestamp("starts_at");
            table.timestamp("ends_at");
            table.big_integer("monthly_credits").nullable();
            table.timestamps();

            table.index(["tenant_id", "app_code", "starts_at"]);
        })
        .await
}
