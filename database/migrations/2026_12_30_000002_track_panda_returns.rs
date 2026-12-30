use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("panda_orders", |table| {
            // The refund that is giving this payment back.
            table.foreign_id("panda_refund_id").nullable().constrained();
            // What the payment provider says has gone back so far.
            table.big_integer("returned_amount").default(0);

            table.index(["panda_refund_id"]);
        })
        .await?;

    tx.schema()
        .create("panda_left_domains", |table| {
            table.id();
            table.foreign_id("panda_license_id").constrained();
            table.string("domain");
            table.timestamp("left_at");

            table.index(["panda_license_id", "left_at"]);
        })
        .await?;
    tx.query(
        "INSERT INTO panda_left_domains (panda_license_id, domain, left_at)
         SELECT id, previous_domain, COALESCE(domain_changed_at, starts_at)
         FROM panda_licenses
         WHERE previous_domain IS NOT NULL",
    )
    .statement()
    .await?;

    tx.schema()
        .alter("panda_licenses", |table| {
            table.drop_column("previous_domain");
        })
        .await
}
