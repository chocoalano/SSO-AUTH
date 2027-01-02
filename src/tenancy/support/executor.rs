//! What support staff ask of a tenant's database, and the worker that asks it.
//!
//! The web process only writes the request and reads the answer. The read itself runs on the
//! `support` queue's worker, as the login of the session's mode, in a read-only transaction, acting
//! as that mode's role. The role's privileges decide what it may see; nothing here widens them.

use std::time::Instant;

use laravel::cache;
use laravel::config::cache::StoreConfig;
use laravel::db::sqlx::{self, AssertSqlSafe, Column, Executor, Row, SqlSafeStr, Statement};
use laravel::db::{AnyConnection, Json};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use super::alerts;
use super::guard::{self, Accepted};
use super::session::{self, current_operator, is_usable, record_in_tenant, result_key};
use crate::jobs::RunSupportStatement;
use crate::models::{
    StatementStatus, SupportEvent, SupportEventKind, SupportMode, SupportSession, SupportStatement, Tenant,
    TenantStatus, User,
};
use crate::tenancy;

/// The most rows a read returns; one more is asked for, to know whether the rest was cut.
const MAX_ROWS: usize = 1_000;
const LONGEST_CELL: usize = 4_096;
const LONGEST_STORED_SQL: usize = 10_000;
const LONGEST_MESSAGE: usize = 300;
const STATEMENT_TIMEOUT: &str = "15s";
const LOCK_TIMEOUT: &str = "5s";
const RESULT_MINUTES: i64 = 10;

/// What a read returned, as text, for the one who asked. It is kept only in the cache.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResultSet {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub truncated: bool,
}

/// Records a request, and asks the worker to run it. A request the guard turns down, or that comes
/// when the session is over, is recorded as refused and goes no further.
pub async fn submit(session: &SupportSession, operator: &User, sql: &str) -> laravel::Result<SupportStatement> {
    let operator = current_operator(operator.id).await?.or_abort(403)?;
    let session = SupportSession::find_or_fail(session.id).await?;
    laravel::abort_unless(session.operator_id == operator.id, 404)?;

    if let Some(reason) = unusable(&session).await? {
        return refuse(&session, sql, reason).await;
    }
    if let Err(refusal) = guard::check(sql) {
        return refuse(&session, sql, refusal.message()).await;
    }

    let statement = create!(SupportStatement {
        session_id: session.id,
        sql: stored(sql),
        status: StatementStatus::Queued,
    })
    .await?;
    RunSupportStatement {
        statement_id: statement.id,
    }
    .dispatch()
    .await?;

    SupportStatement::find_or_fail(statement.id).await
}

/// What a statement returned, to the operator of its session and nobody else.
pub async fn result(statement_id: u64, operator: &User) -> laravel::Result<Option<ResultSet>> {
    let Some(operator) = current_operator(operator.id).await? else {
        return Ok(None);
    };
    let Some(statement) = SupportStatement::find(statement_id).await? else {
        return Ok(None);
    };
    let Some(session) = SupportSession::find(statement.session_id).await? else {
        return Ok(None);
    };
    if session.operator_id != operator.id || !is_usable(&session) {
        return Ok(None);
    }

    cache::get(&result_key(statement.id)).await
}

/// Runs a request on the worker, and writes down how it went. Whatever happens, the request ends
/// as done, failed or refused, and the queue has nothing to retry.
pub async fn run(statement_id: u64) -> laravel::Result<()> {
    let claimed = update!(SupportStatement::query()
        .filter(SupportStatement::id.eq(statement_id) & SupportStatement::status.eq(StatementStatus::Queued)) {
        status: StatementStatus::Running,
    })
    .await?;
    if claimed == 0 {
        return Ok(());
    }
    let mut statement = SupportStatement::find_or_fail(statement_id).await?;
    let session = SupportSession::find_or_fail(statement.session_id).await?;
    let started = Instant::now();
    let took = || i32::try_from(started.elapsed().as_millis()).unwrap_or(i32::MAX);

    match attempt(&statement, &session).await {
        Ok(set) => {
            let columns = Json(set.columns.clone());
            update!(statement {
                status: StatementStatus::Done,
                row_count: Some(i32::try_from(set.rows.len()).unwrap_or(i32::MAX)),
                truncated: set.truncated,
                columns: Some(columns),
                duration_ms: Some(took()),
                finished_at: Some(laravel::now().timestamp()),
            })
            .await?;
        }
        Err(Stop::Refused(reason)) => {
            update!(statement {
                status: StatementStatus::Refused,
                refusal: Some(reason.to_owned()),
                finished_at: Some(laravel::now().timestamp()),
            })
            .await?;
        }
        Err(Stop::Failed(message)) => {
            update!(statement {
                status: StatementStatus::Error,
                error: Some(message),
                duration_ms: Some(took()),
                finished_at: Some(laravel::now().timestamp()),
            })
            .await?;
        }
    }

    Ok(())
}

enum Stop {
    Refused(&'static str),
    /// Why it failed, in words that quote no value of the tenant's.
    Failed(String),
}

fn failed(message: &str) -> Stop {
    Stop::Failed(message.to_owned())
}

async fn attempt(statement: &SupportStatement, session: &SupportSession) -> Result<ResultSet, Stop> {
    let internal = |error: laravel::Error| {
        laravel::report(error);

        failed("Pernyataan tidak bisa dijalankan karena galat di server.")
    };

    if current_operator(session.operator_id).await.map_err(internal)?.is_none() {
        return Err(Stop::Refused("Peran dukungan operator sudah tidak berlaku."));
    }
    if let Some(reason) = unusable(session).await.map_err(internal)? {
        return Err(Stop::Refused(reason));
    }
    let tenant = Tenant::find_or_fail(session.tenant_id).await.map_err(internal)?;
    let accepted = guard::accept(&statement.sql).map_err(|refusal| Stop::Refused(refusal.message()))?;

    // Nothing is read before the tenant has it written down that it was, and by whom.
    if !session::is_recorded(session, SupportEventKind::Opened)
        .await
        .map_err(internal)?
        && let Err(error) = session::record(session, SupportEventKind::Opened).await
    {
        laravel::report(error);

        return Err(failed(
            "Gagal menulis catatan sesi di database tenant; pernyataan tidak dijalankan.",
        ));
    }
    if session.mode == SupportMode::Pii {
        let detail = format!("pernyataan {}: {}", statement.id, short(&statement.sql, 500));
        if let Err(error) = record_in_tenant(session, SupportEventKind::Unmasked.name(), &detail).await {
            laravel::report(error);

            return Err(failed(
                "Gagal menulis catatan pembukaan data sensitif di database tenant; pernyataan tidak dijalankan.",
            ));
        }
        create!(SupportEvent {
            session_id: session.id,
            kind: SupportEventKind::Unmasked,
            detail: Some(format!("pernyataan {}", statement.id)),
        })
        .await
        .map_err(internal)?;
        alerts::unmasked(session).await;
    }

    let set = read(&tenant, session, &accepted).await?;

    // A session closed while the statement ran takes the answer with it.
    let session = SupportSession::find_or_fail(session.id).await.map_err(internal)?;
    if !is_usable(&session) {
        return Err(failed("Sesi berakhir saat pernyataan berjalan, jadi hasilnya dibuang."));
    }
    store(statement.id, &set).await?;

    Ok(set)
}

/// Why a session can't take a statement now, if it can't.
pub(super) async fn unusable(session: &SupportSession) -> laravel::Result<Option<&'static str>> {
    if session.is_closed() {
        return Ok(Some("Sesi sudah ditutup."));
    }
    if !is_usable(session) {
        return Ok(Some("Sesi sudah berakhir."));
    }
    let tenant = Tenant::find_or_fail(session.tenant_id).await?;

    Ok((tenant.status != TenantStatus::Active).then_some("Tenant sedang tidak aktif, jadi databasenya tertutup."))
}

pub(super) async fn refuse(
    session: &SupportSession,
    sql: &str,
    reason: &'static str,
) -> laravel::Result<SupportStatement> {
    let statement = create!(SupportStatement {
        session_id: session.id,
        sql: stored(sql),
        status: StatementStatus::Refused,
        refusal: Some(reason.to_owned()),
        finished_at: Some(laravel::now().timestamp()),
    })
    .await?;
    alerts::refused(session).await;

    Ok(statement)
}

/// The text as it was typed, as far as the table can keep it: it has to say something, and
/// PostgreSQL keeps no NUL.
fn stored(sql: &str) -> String {
    if sql.trim().is_empty() {
        return "(kosong)".to_owned();
    }

    short(&sql.replace('\0', "\u{fffd}"), LONGEST_STORED_SQL)
}

fn short(text: &str, longest: usize) -> String {
    text.chars().take(longest).collect()
}

/// Keeps what was read for a few minutes, where only the operator's own session asks for it. A
/// cache that lives in the platform's database would keep it there, so that is refused.
async fn store(statement_id: u64, set: &ResultSet) -> Result<(), Stop> {
    if !kept_outside_the_database() {
        return Err(failed(
            "Hasil tidak tersedia. Ajukan ulang pernyataannya; bila berulang, hubungi pengelola platform.",
        ));
    }

    cache::put(&result_key(statement_id), set, RESULT_MINUTES.minutes())
        .await
        .map_err(|error| {
            laravel::report(error);

            failed("Hasil tidak bisa disimpan sementara.")
        })
}

/// Whether what the cache keeps is kept outside the platform's database, which is the only place
/// what a tenant held may rest, and then only briefly.
pub(super) fn kept_outside_the_database() -> bool {
    let config = laravel::config();

    config.cache.stores.get(&config.cache.default).is_some_and(|store| {
        matches!(
            store,
            StoreConfig::Redis(_) | StoreConfig::Memory | StoreConfig::Custom(_)
        )
    })
}

/// Runs the statement, as the mode's role, and returns at most `MAX_ROWS` of it as text.
async fn read(tenant: &Tenant, session: &SupportSession, accepted: &Accepted) -> Result<ResultSet, Stop> {
    let unavailable = |error: laravel::Error| {
        laravel::report(error);

        failed("Koneksi dukungan ke database tenant tidak tersedia.")
    };
    let role = tenancy::role_name(tenant, &format!("support_{}", session.mode.name()))
        .map_err(|error| unavailable(error.into()))?;
    let connection = tenancy::support_connection(tenant, session.mode).map_err(unavailable)?;
    let outcome = read_on(&connection, &role, accepted).await;
    connection.close().await;

    outcome
}

async fn read_on(connection: &AnyConnection, role: &str, accepted: &Accepted) -> Result<ResultSet, Stop> {
    let AnyConnection::Postgres(connection) = connection else {
        return Err(failed("Koneksi dukungan ke database tenant tidak tersedia."));
    };
    let mut tx = connection.begin().await.map_err(|error| {
        laravel::report(error);

        failed("Koneksi dukungan ke database tenant tidak tersedia.")
    })?;
    let outcome = async {
        let mut native = tx.native().await.map_err(|error| {
            laravel::report(error);

            failed("Koneksi dukungan ke database tenant tidak tersedia.")
        })?;
        let native = &mut *native;

        // `SET ROLE` takes nothing of the role's own settings, so everything is set here, for this
        // transaction alone. The first line is the one that makes the rest unable to write.
        for setting in [
            "SET TRANSACTION READ ONLY".to_owned(),
            format!(r#"SET LOCAL ROLE "{role}""#),
            "SET LOCAL search_path TO pg_catalog, hrms".to_owned(),
            format!("SET LOCAL statement_timeout = '{STATEMENT_TIMEOUT}'"),
            format!("SET LOCAL lock_timeout = '{LOCK_TIMEOUT}'"),
            "SET LOCAL idle_in_transaction_session_timeout = '30s'".to_owned(),
            "SET LOCAL TIME ZONE 'UTC'".to_owned(),
        ] {
            sqlx::query(AssertSqlSafe(setting))
                .execute(&mut *native)
                .await
                .map_err(describe)?;
        }
        let acting: String = sqlx::query_scalar("SELECT current_user::text")
            .fetch_one(&mut *native)
            .await
            .map_err(describe)?;
        if acting != role {
            return Err(failed(
                "Sesi tidak berjalan sebagai role dukungan yang semestinya; dihentikan.",
            ));
        }

        match accepted {
            Accepted::Explain(sql) => explain(native, sql).await,
            Accepted::Read(sql) => rows(native, sql).await,
        }
    }
    .await;
    // Nothing was written, and nothing is kept: the transaction only ever ends by being undone.
    let _ = tx.rollback().await;

    outcome
}

async fn rows(native: &mut sqlx::PgConnection, sql: &str) -> Result<ResultSet, Stop> {
    let prepared = native
        .prepare(AssertSqlSafe(sql.to_owned()).into_sql_str())
        .await
        .map_err(describe)?;
    let columns: Vec<String> = prepared
        .columns()
        .iter()
        .map(|column| column.name().to_owned())
        .collect();

    // Every column comes back as text, whatever its type, under a name of the wrapper's own, so
    // that duplicate and unnamed columns need no care. The server also cuts each cell, so a huge one is
    // never sent over the wire only to be thrown away.
    let list = (0..columns.len())
        .map(|i| format!("left(t.c{i}::text, {LONGEST_CELL})"))
        .collect::<Vec<_>>()
        .join(", ");
    let names = (0..columns.len())
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let alias = if columns.is_empty() {
        "t".to_owned()
    } else {
        format!("t({names})")
    };
    let wrapped = format!("SELECT {list} FROM ({sql}) AS {alias} LIMIT {}", MAX_ROWS + 1);
    let fetched = sqlx::query(AssertSqlSafe(wrapped))
        .fetch_all(&mut *native)
        .await
        .map_err(describe)?;

    let mut rows = fetched
        .iter()
        .map(|row| {
            (0..columns.len())
                .map(|i| {
                    row.try_get::<Option<String>, _>(i)
                        .map(|cell| cell.map(|text| short(&text, LONGEST_CELL)))
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(describe)?;
    let truncated = rows.len() > MAX_ROWS;
    rows.truncate(MAX_ROWS);

    Ok(ResultSet {
        columns,
        rows,
        truncated,
    })
}

/// A plan comes back as lines of text, which is all of it that is shown.
async fn explain(native: &mut sqlx::PgConnection, sql: &str) -> Result<ResultSet, Stop> {
    let fetched = sqlx::query(AssertSqlSafe(sql.to_owned()))
        .fetch_all(&mut *native)
        .await
        .map_err(describe)?;
    let mut rows = Vec::new();

    for row in &fetched {
        let line: Option<String> = row
            .try_get(0)
            .map_err(|_| failed("Format EXPLAIN ini belum didukung; pakai keluaran teks."))?;
        rows.push(vec![line.map(|text| short(&text, LONGEST_CELL))]);
    }
    let truncated = rows.len() > MAX_ROWS;
    rows.truncate(MAX_ROWS);

    Ok(ResultSet {
        columns: vec!["QUERY PLAN".to_owned()],
        rows,
        truncated,
    })
}

/// What the database said, in words that hold nothing the tenant stored. The database quotes the
/// value it choked on in many of its errors, and an error is kept on the platform, so only the
/// kinds whose messages name no data are passed on: what is wrong with the statement itself, its
/// privileges, and the limits.
fn describe(error: sqlx::Error) -> Stop {
    let Some(database) = error.as_database_error() else {
        laravel::report(laravel::Error::msg("a support statement failed outside the database"));

        return failed("Koneksi ke database tenant terputus atau gagal.");
    };
    let code = database.code().map(|code| code.into_owned()).unwrap_or_default();

    Stop::Failed(match code.as_str() {
        "57014" => "Waktu habis: pernyataan dihentikan setelah 15 detik (statement timeout).".to_owned(),
        "55P03" => "Menunggu kunci terlalu lama: dihentikan setelah 5 detik (lock timeout).".to_owned(),
        code if code.starts_with("42") => short(database.message(), LONGEST_MESSAGE),
        code => format!("Galat data atau batas dari database (kode {code}); nilainya tidak dicatat."),
    })
}
