use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("sub").unique();
            table.string("name");
            table.string("email");
            table.string("password").nullable();
            table.remember_token();
            table.boolean("suspended").default(false);
            table.boolean("deleted").default(false);
            table.timestamps();
        })
        .await
}
