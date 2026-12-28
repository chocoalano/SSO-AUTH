use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("signing_keys", |table| {
            table.id();
            table.string("kid").length(32).unique();
            table.text("private_key");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .alter("oauth_codes", |table| {
            table.string("scope").nullable();
            table.text("nonce").nullable();
            table.big_integer("auth_time").nullable();
        })
        .await?;

    tx.schema()
        .alter("oauth_tokens", |table| {
            table.string("scope").nullable();
            table.big_integer("auth_time").nullable();
        })
        .await
}
