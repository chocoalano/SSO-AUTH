use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenants", |table| {
            table.id();
            table.string("name");
            table.string("slug").unique();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("memberships", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table
                .foreign_id("user_id")
                .nullable()
                .references("users")
                .cascade_on_delete();
            table.string("email");
            table.string("role").length(16);
            table.string("status").length(16);
            table.timestamps();

            table.unique(["tenant_id", "email"]);
            table.index(["user_id", "status"]);
        })
        .await?;

    tx.schema()
        .create("tenant_applications", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.string("app_code").length(16);
            table.timestamp("disabled_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "app_code"]);
        })
        .await?;

    tx.schema()
        .create("companies", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.string("code").length(16);
            table.string("name");
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.unique(["tenant_id", "code"]);
        })
        .await?;

    tx.schema()
        .create("branches", |table| {
            table.id();
            table.foreign_id("company_id").constrained().cascade_on_delete();
            table.string("name");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .alter("audit_events", |table| {
            table.big_integer("tenant_id").nullable().index();
            table.string("target").nullable();
        })
        .await?;

    tx.schema()
        .alter("oauth_clients", |table| {
            table.string("app_code").length(16).nullable();
            table.string("launch_url").nullable();
        })
        .await
}
