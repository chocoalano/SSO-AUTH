use laravel::model::{HasMany, model};
use laravel::time::Timestamp;

/// Companies and branches live in each tenant's own database: query them through `tenancy::on_core`.
#[model]
pub struct Company {
    pub id: u64,
    /// Other applications refer to the company by this, so it never changes.
    pub code: String,
    pub name: String,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub branches: HasMany<Branch>,
}

#[model]
pub struct Branch {
    pub id: u64,
    pub company_id: u64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
