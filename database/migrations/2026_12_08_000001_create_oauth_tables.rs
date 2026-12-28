use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("oauth_clients", |table| {
            table.id();
            table.string("client_id").unique();
            table.string("name");
            table.string("secret_hash").nullable();
            table.text("redirect_uris");
            table.string("post_logout_redirect_uri").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("oauth_codes", |table| {
            table.id();
            table.string("code_hash").unique();
            table.foreign_id("oauth_client_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.text("redirect_uri");
            table.string("code_challenge");
            table.timestamp("expires_at");
            table.timestamp("used_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("oauth_tokens", |table| {
            table.id();
            table.foreign_id("oauth_client_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("access_token_hash").unique();
            table.timestamp("access_expires_at");
            table.string("refresh_token_hash").unique();
            table.timestamp("refresh_expires_at");
            table.timestamp("revoked_at").nullable();
            table.timestamps();

            table.index(["user_id", "oauth_client_id"]);
        })
        .await
}
