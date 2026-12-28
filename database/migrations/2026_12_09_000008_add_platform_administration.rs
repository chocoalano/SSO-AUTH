use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.timestamp("superadmin_at").nullable();
        })
        .await?;

    tx.schema()
        .alter("audit_events", |table| {
            table.string("reason").nullable();
        })
        .await?;

    tx.schema()
        .alter("oauth_clients", |table| {
            table.timestamp("disabled_at").nullable();
        })
        .await?;

    tx.schema()
        .create("notification_deliveries", |table| {
            table.id();
            table.foreign_id("oauth_client_id").constrained().cascade_on_delete();
            table.string("subject").length(64);
            table.string("event").length(128);
            table.boolean("delivered");
            table.string("error").length(500).nullable();
            table.timestamp("created_at");

            table.index(["oauth_client_id", "id"]);
            table.index("created_at");
        })
        .await
}
