use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("oauth_clients", |table| {
            table.string("previous_secret_hash").nullable();
            table.timestamp("previous_secret_expires_at").nullable();
            table.timestamp("secret_rotated_at").nullable();
        })
        .await
}
