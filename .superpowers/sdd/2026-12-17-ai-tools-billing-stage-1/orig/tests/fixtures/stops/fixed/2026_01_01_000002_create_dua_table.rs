use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("dua", |table| {
            table.id();
            table.integer("angka").nullable();
        })
        .await
}
