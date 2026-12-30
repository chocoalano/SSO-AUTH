use laravel::model::{BelongsTo, create, model};
use laravel::time::Timestamp;

use crate::models::{Tenant, User};

#[model]
pub struct AuditEvent {
    pub id: u64,
    pub user_id: Option<u64>,
    pub tenant_id: Option<u64>,
    pub action: String,
    pub target: Option<String>,
    pub ip_address: Option<String>,
    /// Why the platform's operator did it.
    pub reason: Option<String>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}

impl AuditEvent {
    pub async fn record(
        user_id: impl Into<Option<u64>>,
        action: &str,
        ip_address: Option<String>,
    ) -> laravel::Result<()> {
        create!(AuditEvent {
            user_id: user_id.into(),
            action: action,
            ip_address: ip_address,
        })
        .await?;

        Ok(())
    }

    /// A change made from the superadmin panel, about a tenant when there is one.
    pub async fn record_admin(
        admin: &User,
        tenant: Option<&Tenant>,
        action: &str,
        target: impl Into<String>,
        reason: &str,
    ) -> laravel::Result<()> {
        create!(AuditEvent {
            user_id: Some(admin.id),
            tenant_id: tenant.map(|tenant| tenant.id),
            action: action,
            target: Some(target.into()),
            reason: Some(reason.to_owned()),
        })
        .await?;

        Ok(())
    }

    /// Keeps the email that was tried, so an attack can be traced to the accounts it aimed at.
    pub async fn record_failed_login(user_id: Option<u64>, email: &str, ip_address: String) -> laravel::Result<()> {
        create!(AuditEvent {
            user_id: user_id,
            action: "login_failed",
            target: Some(email.to_owned()),
            ip_address: Some(ip_address),
        })
        .await?;

        Ok(())
    }

    /// Something that happened to what a person holds themselves, outside any tenant.
    pub async fn record_own(user_id: Option<u64>, action: &str, target: impl Into<String>) -> laravel::Result<()> {
        create!(AuditEvent {
            user_id: user_id,
            action: action,
            target: Some(target.into()),
        })
        .await?;

        Ok(())
    }

    /// A change the platform's operator made from the command line.
    pub async fn record_operator(tenant: &Tenant, action: &str) -> laravel::Result<()> {
        Self::record_system(tenant, action, tenant.name.clone()).await
    }

    /// Something that happened to a tenant without a member doing it.
    pub async fn record_system(tenant: &Tenant, action: &str, target: impl Into<String>) -> laravel::Result<()> {
        create!(AuditEvent {
            tenant_id: Some(tenant.id),
            action: action,
            target: Some(target.into()),
        })
        .await?;

        Ok(())
    }

    /// A change a member made to their tenant.
    pub async fn record_change(
        actor: &User,
        tenant: &Tenant,
        action: &str,
        target: impl Into<String>,
    ) -> laravel::Result<()> {
        create!(AuditEvent {
            user_id: Some(actor.id),
            tenant_id: Some(tenant.id),
            action: action,
            target: Some(target.into()),
        })
        .await?;

        Ok(())
    }
}
