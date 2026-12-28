use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Someone who signs up through a provider has no password until they ask for one.
    tx.schema()
        .alter("users", |table| {
            table.string("password").nullable().change();
        })
        .await?;

    tx.schema()
        .create("social_accounts", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("provider").length(16);
            table.string("provider_user_id");
            table.timestamps();

            table.unique(["provider", "provider_user_id"]);
            table.unique(["user_id", "provider"]);
        })
        .await
}
