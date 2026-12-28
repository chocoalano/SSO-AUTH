use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tenants", |table| {
            table.uuid("public_id").default(db::raw!("gen_random_uuid()")).unique();
            table.string("status").length(16).default("requested");
            table.string("database_name").length(63).nullable();
            table.string("provisioning_step").nullable();
            table.string("provisioning_error").nullable();
        })
        .await?;

    tx.schema()
        .alter("tenant_applications", |table| {
            table.string("status").length(16).default("provisioning");
            table.string("error").nullable();
        })
        .await?;

    tx.query("UPDATE tenant_applications SET status = 'disabled' WHERE disabled_at IS NOT NULL")
        .statement()
        .await?;

    tx.schema()
        .create("tenant_database_roles", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.string("capability").length(16);
            table.string("username").length(63);
            table.text("secret");
            table.timestamps();

            table.unique(["tenant_id", "capability"]);
        })
        .await
}
