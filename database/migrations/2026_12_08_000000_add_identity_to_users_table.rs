use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table
                .uuid("public_id")
                .default(db::raw!("gen_random_uuid()"))
                .unique();
            table.timestamp("suspended_at").nullable();
        })
        .await?;

    tx.schema()
        .create("audit_events", |table| {
            table.id();
            table.big_integer("user_id").nullable().index();
            table.string("action");
            table.string("ip_address").length(45).nullable();
            table.timestamp("created_at").use_current();
        })
        .await
}
