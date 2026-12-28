use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("oauth_clients", |table| {
            table.string("backchannel_logout_uri").nullable();
            table.string("events_uri").nullable();
        })
        .await?;

    // Tokens are pruned, but an application keeps what it learned, so who ever signed in where is
    // remembered for as long as the account exists.
    tx.schema()
        .create("oauth_connections", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("oauth_client_id").constrained().cascade_on_delete();
            table.timestamps();

            table.unique(["user_id", "oauth_client_id"]);
        })
        .await?;

    tx.query(
        "INSERT INTO oauth_connections (user_id, oauth_client_id, created_at, updated_at) \
         SELECT DISTINCT user_id, oauth_client_id, now(), now() FROM oauth_tokens",
    )
    .statement()
    .await?;

    tx.schema()
        .alter("users", |table| {
            table.string("pending_email").nullable();
            table.string("email_change_hash").nullable();
            table.timestamp("email_change_expires_at").nullable();
        })
        .await
}
