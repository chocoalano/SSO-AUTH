use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// What an operator asked of the database, and how it went. The statement's text never changes; how
/// it went is written once, when it ends. Results are not kept here, only their size.
#[model]
pub struct SupportStatement {
    pub id: u64,
    pub session_id: u64,
    pub sql: String,
    pub status: StatementStatus,
    /// Why the guard turned it down, in words that don't quote the statement.
    pub refusal: Option<String>,
    pub row_count: Option<i32>,
    #[default]
    pub truncated: bool,
    /// The columns the statement asked for, never their values.
    pub columns: Option<Json<Vec<String>>>,
    pub duration_ms: Option<i32>,
    pub error: Option<String>,
    /// The change this statement carried out, when it was one; a read has none.
    pub change_request_id: Option<u64>,
    #[default]
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,
}

impl SupportStatement {
    pub fn is_finished(&self) -> bool {
        self.finished_at.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum StatementStatus {
    Queued,
    Running,
    Done,
    Error,
    Refused,
}
