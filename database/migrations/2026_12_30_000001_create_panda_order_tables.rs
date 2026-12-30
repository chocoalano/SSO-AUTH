use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("panda_licenses", |table| {
            // Absent until the holder opens their licenses with a verified email address.
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.string("previous_domain").nullable();
            table.timestamp("domain_changed_at").nullable();
            // The last reminder sent for the current end date, in days before it.
            table.big_integer("reminded_days").nullable();

            table.index(["user_id"]);
        })
        .await?;

    tx.schema()
        .create("panda_terms", |table| {
            table.id();
            table.string("hash").length(43).unique();
            table.text("body");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("panda_orders", |table| {
            table.id();
            // Also the order ID that the payment provider knows it by.
            table.string("number").length(50).unique();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.foreign_id("panda_license_id").nullable().constrained();
            table.foreign_id("panda_terms_id").references("panda_terms");
            table.string("kind").length(16);
            table.string("status").length(16);
            table.string("edition").length(16);
            table.string("domain").nullable();
            table.big_integer("months");
            table.big_integer("monthly_amount");
            table.big_integer("amount");
            // What an upgrade was priced for; it is worth something else once this has moved.
            table.timestamp("license_ends_at").nullable();
            table.string("buyer_name");
            table.string("buyer_email");
            table.boolean("sandbox");
            table.string("redirect_url").length(1024).nullable();
            table.string("payment_type").nullable();
            table.timestamp("paid_at").nullable();
            table.string("review").length(16).nullable();
            table.timestamps();

            table.index(["user_id"]);
            table.index(["panda_license_id"]);
            table.index(["status", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("panda_refunds", |table| {
            table.id();
            table.foreign_id("panda_license_id").constrained();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            // Outlives the account, so that a new one with the same address isn't a new buyer.
            table.string("buyer_email");
            table.boolean("by_right");
            table.string("reason").length(1000).nullable();
            // Erased as soon as the refund is settled.
            table.text("destination").nullable();
            table.string("status").length(16);
            table.big_integer("amount").nullable();
            table.string("note").nullable();
            table.timestamp("decided_at").nullable();
            table.timestamps();

            table.index(["panda_license_id"]);
            table.index(["buyer_email"]);
        })
        .await
}
