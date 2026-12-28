use laravel::db::AnyTransaction;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::Model;
use spatie_permission::TeamRole;

use crate::models::User;

/// The catalog as it was when access control arrived. A later application gets its own migration.
const APPS: &str = "('hrms'), ('fatms'), ('gams'), ('itms'), ('mtcms'), ('erp'), ('invms'), ('crm'), ('pos')";

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    spatie_permission::migrate_for::<TeamRole>(tx).await?;

    for (table, suffixes) in [
        ("permissions", "('.access'), ('.manage')"),
        ("roles", "('.user'), ('.admin')"),
    ] {
        // Built only from the constants above.
        tx.query(AssertSqlSafe(format!(
            "INSERT INTO {table} (name, guard_name, created_at, updated_at) \
             SELECT app.code || kind.suffix, 'web', now(), now() \
             FROM (VALUES {APPS}) AS app(code) CROSS JOIN (VALUES {suffixes}) AS kind(suffix)"
        )))
        .statement()
        .await?;
    }

    tx.query(
        "INSERT INTO role_has_permissions (role_id, permission_id) \
         SELECT r.id, p.id FROM roles r \
         JOIN permissions p ON split_part(p.name, '.', 1) = split_part(r.name, '.', 1) \
         WHERE p.name LIKE '%.access' OR r.name LIKE '%.admin'",
    )
    .statement()
    .await?;

    // Owners keep what they could already open; everyone else is given access in the console.
    tx.query(AssertSqlSafe(format!(
        "INSERT INTO model_has_roles (role_id, model_type, model_id, team_id) \
         SELECT r.id, '{}', m.user_id, m.tenant_id FROM memberships m \
         JOIN tenant_applications a ON a.tenant_id = m.tenant_id AND a.disabled_at IS NULL \
         JOIN roles r ON r.name = lower(a.app_code) || '.admin' \
         WHERE m.role = 'owner' AND m.status = 'active'",
        User::META.morph
    )))
    .statement()
    .await?;

    Ok(())
}
