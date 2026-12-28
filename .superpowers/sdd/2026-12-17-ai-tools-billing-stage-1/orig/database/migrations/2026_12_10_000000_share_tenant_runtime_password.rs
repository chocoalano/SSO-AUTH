use laravel::db::AnyTransaction;

/// Runtime roles share one password from the environment, so the registry keeps none. Run
/// `tenants:provision` afterwards: it gives every role the shared password.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tenant_database_roles", |table| {
            table.drop_column("secret");
            table.integer("credential_version").default(1);
        })
        .await
}
