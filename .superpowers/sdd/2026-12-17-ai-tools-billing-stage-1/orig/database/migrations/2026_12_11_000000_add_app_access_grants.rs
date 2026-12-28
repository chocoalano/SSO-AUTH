use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tenant_applications", |table| {
            // Whether the application may give and take away access on the tenant's behalf.
            table.boolean("manages_access").default(false);
        })
        .await?;

    tx.schema()
        .create("app_access_grants", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            // The record outlives the invitation: limits and clean-up read it.
            table
                .foreign_id("membership_id")
                .nullable()
                .references("memberships")
                .null_on_delete();
            table.string("email");
            table.string("name");
            table.string("app_code").length(16);
            table.foreign_id("oauth_client_id").constrained().cascade_on_delete();
            table
                .foreign_id("actor_user_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("kind").length(8);
            table.boolean("created_membership").default(false);
            table.timestamp("applied_at").nullable();
            table.timestamp("withdrawn_at").nullable();
            table.timestamp("notified_at").nullable();
            table.timestamp("reported_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "oauth_client_id", "created_at"]);
            table.index(["membership_id"]);
        })
        .await?;

    Ok(())
}
