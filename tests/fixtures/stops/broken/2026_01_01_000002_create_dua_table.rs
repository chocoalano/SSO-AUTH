use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE dua (angka int)").unprepared().await?;
    tx.query("CREATE TABLE tiga (angka tipe_yang_tidak_ada)").unprepared().await?;

    Ok(())
}
