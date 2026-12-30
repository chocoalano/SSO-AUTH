use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("panda_licenses", |table| {
            table.id();
            table.text("key");
            table.string("key_hash").length(43).unique();
            table.string("key_hint").length(4);
            table.string("edition").length(16);
            table.string("holder_name");
            table.string("holder_email");
            table.string("domain").nullable();
            table.timestamp("starts_at");
            table.timestamp("ends_at");
            table.timestamp("revoked_at").nullable();
            table.timestamp("last_checked_at").nullable();
            table.string("last_checked_host").nullable();
            table.string("last_checked_version").nullable();
            table.timestamp("mismatched_at").nullable();
            table.string("mismatched_host").nullable();
            table.timestamps();

            table.index(["ends_at"]);
        })
        .await?;

    tx.schema()
        .create("panda_signing_keys", |table| {
            table.id();
            table.string("kid").length(32).unique();
            table.text("private_key");
            // Unique, so there is never a second active key; replaced keys have none.
            table.string("role").length(16).nullable().unique();
            table.timestamps();
        })
        .await
}
