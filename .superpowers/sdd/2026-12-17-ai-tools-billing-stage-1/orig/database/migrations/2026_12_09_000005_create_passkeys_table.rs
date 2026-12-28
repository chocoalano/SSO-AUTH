use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("passkeys", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name");
            table.text("credential_id").unique();
            table.text("public_key");
            table.big_integer("algorithm");
            table.big_integer("sign_count");
            table.timestamp("last_used_at").nullable();
            table.timestamps();

            table.index(["user_id"]);
        })
        .await
}
