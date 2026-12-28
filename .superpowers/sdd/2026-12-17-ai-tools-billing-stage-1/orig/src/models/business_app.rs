use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// A business application tenants can activate, and that ESAS signs people in to.
#[model]
pub struct BusinessApp {
    pub id: u64,
    pub code: String,
    pub area: String,
    pub summary: String,
    pub category: Group,
    /// Codes of the applications that must be active first.
    pub requires: Json<Vec<String>>,
    pub position: i64,
    /// No longer offered; tenants that have it keep it.
    pub retired_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl BusinessApp {
    pub fn is_retired(&self) -> bool {
        self.retired_at.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Fondasi,
    Operasional,
    Penjualan,
}
