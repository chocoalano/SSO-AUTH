use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

/// A customer organization. It owns companies, members and the applications it has activated.
#[model]
pub struct Tenant {
    pub id: u64,
    /// The identifier other applications know this tenant by. It never changes.
    #[default]
    pub public_id: Uuid,
    pub name: String,
    pub slug: String,
    #[default]
    pub status: TenantStatus,
    /// Absent until provisioning has started.
    pub database_name: Option<String>,
    pub provisioning_step: Option<String>,
    pub provisioning_error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub memberships: HasMany<Membership>,
}

impl Tenant {
    /// The user's role here, when their membership is active.
    pub async fn role_of(&self, user: &User) -> laravel::Result<Option<Role>> {
        let query = Membership::tenant_id.eq(self.id)
            & Membership::user_id.eq(user.id)
            & Membership::status.eq(MembershipStatus::Active);

        Ok(Membership::first_where(query).await?.map(|membership| membership.role))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TenantStatus {
    Requested,
    Provisioning,
    Active,
    Failed,
    Suspended,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationStatus {
    Provisioning,
    Active,
    Failed,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Admin,
    Member,
    /// Someone an application let in for themselves: they open applications, never the console.
    Employee,
}

impl Role {
    /// Whether the role can change the tenant and the people in it.
    pub fn manages(self) -> bool {
        matches!(self, Role::Owner | Role::Admin)
    }

    pub fn uses_console(self) -> bool {
        self != Role::Employee
    }
}

const NO_CONSOLE: &str = "Akun karyawan tidak punya akses console.";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MembershipStatus {
    Active,
    Invited,
    Suspended,
}

#[model]
pub struct Membership {
    pub id: u64,
    pub tenant_id: u64,
    /// Absent until the invitation is accepted.
    pub user_id: Option<u64>,
    pub email: String,
    pub role: Role,
    pub status: MembershipStatus,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub tenant: BelongsTo<Tenant>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}

/// Disabling keeps the row, so reactivating finds the application's history.
#[model]
pub struct TenantApplication {
    pub id: u64,
    pub tenant_id: u64,
    pub app_code: String,
    #[default]
    pub status: ApplicationStatus,
    pub error: Option<String>,
    pub disabled_at: Option<Timestamp>,
    #[default]
    pub manages_access: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The role that signs in to one part of a tenant's database.
#[model]
pub struct TenantDatabaseRole {
    pub id: u64,
    pub tenant_id: u64,
    pub capability: String,
    pub username: String,
    /// Which credential the role was last given. Every role signs in with the shared password.
    #[default]
    pub credential_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct TenantPolicy;

#[policy]
impl TenantPolicy {
    pub async fn view(user: &User, tenant: &Tenant) -> laravel::Result<Access> {
        Ok(match tenant.role_of(user).await? {
            Some(Role::Employee) => Access::deny(NO_CONSOLE),
            Some(_) if tenant.status == TenantStatus::Suspended => Access::deny("Tenant ini sedang ditangguhkan."),
            Some(_) => Access::allow(),
            None => Access::deny_as_not_found(),
        })
    }

    pub async fn manage(user: &User, tenant: &Tenant) -> laravel::Result<Access> {
        Ok(match tenant.role_of(user).await? {
            Some(Role::Owner | Role::Admin) => Access::allow(),
            Some(Role::Member) => Access::deny("Hanya pemilik dan admin yang bisa mengelola tenant ini."),
            Some(Role::Employee) => Access::deny(NO_CONSOLE),
            None => Access::deny_as_not_found(),
        })
    }

    pub async fn manage_owners(user: &User, tenant: &Tenant) -> laravel::Result<Access> {
        Ok(match tenant.role_of(user).await? {
            Some(Role::Owner) => Access::allow(),
            Some(Role::Employee) => Access::deny(NO_CONSOLE),
            Some(_) => Access::deny("Hanya pemilik yang bisa mengubah pemilik."),
            None => Access::deny_as_not_found(),
        })
    }
}
