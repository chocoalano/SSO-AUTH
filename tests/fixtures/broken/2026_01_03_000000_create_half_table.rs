use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE half (id int)").unprepared().await?;
    tx.query("SELECT 1 FROM nowhere").unprepared().await?;

    Ok(())
}
