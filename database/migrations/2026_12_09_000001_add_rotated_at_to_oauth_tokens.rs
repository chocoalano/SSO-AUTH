use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("oauth_tokens", |table| {
            table.timestamp("rotated_at").nullable();
        })
        .await
}
