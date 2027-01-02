//! Changes to a tenant's data: proposed, rehearsed, decided about by a second person, and carried
//! out only if they come out as they were shown.
//!
//! Nothing here holds a transaction open between requests. The rehearsal and the execution each
//! open one, run the change as the tenant's write role, and end it within seconds: the rehearsal by
//! undoing it, the execution by committing it only if what it did is what the second person saw.
//! What they saw is kept for four hours in the cache, never in the platform's database, which keeps
//! only how many rows, which table, and a hash that stands for the rest.

use std::time::Instant;

use laravel::cache;
use laravel::db::AnyConnection;
use laravel::db::sqlx::{self, AssertSqlSafe, Row};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::alerts;
use super::classification::{open_columns, registry};
use super::executor;
use super::guard::{self, WritePlan};
use super::session::{current_operator, is_usable};
use crate::jobs::{DryRunChange, ExecuteChange};
use crate::models::{
    ChangeKind, ChangeStatus, StatementStatus, SupportChangeRequest, SupportEvent, SupportEventKind, SupportRole,
    SupportSession, SupportStatement, Tenant, User,
};
use crate::tenancy;

/// How long a proposal can be approved and carried out.
const LIFETIME_HOURS: i64 = 4;
/// The most rows one change may touch, whoever approves it.
pub const MAX_ROWS: usize = 10_000;
/// A change of more rows than this can only be approved by an admin.
pub const ADMIN_ABOVE: usize = 1_000;
/// How many rows of a preview are kept to be shown; the hash covers them all.
const PREVIEW_ROWS: usize = 200;
const LONGEST_CELL: usize = 4_096;
const LONGEST_MESSAGE: usize = 300;
const STATEMENT_TIMEOUT: &str = "15s";
const LOCK_TIMEOUT: &str = "5s";
const IDLE_TIMEOUT: &str = "10s";

/// Why a decision was not taken. None of them quotes anything of the tenant's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeRefusal {
    NotAnApprover,
    SameAsProposer,
    NeedsAdmin,
    Expired,
    SessionNotOpen,
    HashChanged,
    NotPreviewed,
    /// What was shown is no longer kept, so the approver cannot be said to have seen it.
    PreviewGone,
    AlreadyDecided,
}

impl ChangeRefusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotAnApprover => "Hanya penyetuju dukungan yang boleh memutuskan usul perubahan.",
            Self::SameAsProposer => "Usul tidak boleh diputuskan oleh orang yang mengusulkannya.",
            Self::NeedsAdmin => "Perubahan lebih dari 1.000 baris hanya bisa disetujui admin dukungan.",
            Self::Expired => "Usul sudah kedaluwarsa.",
            Self::SessionNotOpen => "Sesi dukungan induk usul ini sudah ditutup atau berakhir.",
            Self::HashChanged => {
                "Pratinjau berubah sejak Anda melihatnya. Buka usul ini lagi dan periksa pratinjau terbaru."
            }
            Self::NotPreviewed => "Usul ini belum punya pratinjau yang bisa disetujui.",
            Self::PreviewGone => {
                "Pratinjau usul ini tidak tersedia lagi, jadi tidak bisa disetujui. Minta pengusul membuat ulang usulnya."
            }
            Self::AlreadyDecided => "Usul ini sudah diputuskan atau tidak bisa diputuskan lagi.",
        }
    }
}

/// What a change would do, as the second person is shown it. Sensitive columns are not in it: the
/// write role cannot read them, so they are only named.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preview {
    pub table: String,
    pub kind: ChangeKind,
    /// How many rows it touches; the lists below hold the first of them.
    pub rows: usize,
    pub columns: Vec<String>,
    /// Columns of the table that are not shown, because they are sensitive.
    pub hidden: Vec<String>,
    pub before: Vec<Vec<Option<String>>>,
    pub after: Vec<Vec<Option<String>>>,
    pub needs_admin: bool,
    pub hash: String,
}

/// Records a proposal, and asks the worker to rehearse it. One the guard turns down is recorded as
/// refused and goes no further.
pub async fn propose(session: &SupportSession, operator: &User, sql: &str) -> laravel::Result<SupportChangeRequest> {
    let operator = current_operator(operator.id).await?.or_abort(403)?;
    let session = SupportSession::find_or_fail(session.id).await?;
    laravel::abort_unless(session.operator_id == operator.id, 404)?;
    if let Some(reason) = executor::unusable(&session).await? {
        invalid!(sql => reason);
    }

    let plan = match guard::accept_write(sql) {
        Ok(plan) => plan,
        Err(refusal) => {
            executor::refuse(&session, sql, refusal.message()).await?;
            invalid!(sql => refusal.message());
        }
    };
    let mut request = create!(SupportChangeRequest {
        session_id: session.id,
        proposer_id: operator.id,
        sql: sql,
        kind: plan.kind,
        table_name: plan.table.clone(),
        status: ChangeStatus::Proposed,
        expires_at: laravel::now().plus(LIFETIME_HOURS.hours()).timestamp(),
    })
    .await?;
    log(
        &request,
        SupportEventKind::ChangeProposed,
        format!("tabel {}, jenis {}", plan.table, plan.kind.name()),
    )
    .await?;

    if let Err(error) = (DryRunChange { request_id: request.id }).dispatch().await {
        request.failure = Some("antrean_gagal".to_owned());
        request.advance(ChangeStatus::Proposed, ChangeStatus::Failed).await?;

        return Err(error);
    }

    SupportChangeRequest::find_or_fail(request.id).await
}

/// What a change was shown to be, to its proposer and to those who may decide about it, and nobody
/// else. Each time someone other than the proposer reads it, the platform's log says so.
pub async fn preview(request_id: u64, user: &User) -> laravel::Result<Option<Preview>> {
    let Some(user) = current_operator(user.id).await? else {
        return Ok(None);
    };
    let Some(request) = SupportChangeRequest::find(request_id).await? else {
        return Ok(None);
    };
    let may_see = request.proposer_id == user.id
        || user
            .support_role
            .is_some_and(|role| role.at_least(SupportRole::Approver));
    if !may_see {
        return Ok(None);
    }

    let shown: Option<Preview> = cache::get(&preview_key(request.id)).await?;
    if shown.is_some() && request.proposer_id != user.id {
        log(
            &request,
            SupportEventKind::PreviewSeen,
            format!("pratinjau dibaca oleh pengguna {}", user.id),
        )
        .await?;
    }

    Ok(shown)
}

pub fn preview_key(request_id: u64) -> String {
    format!("support:preview:{request_id}")
}

/// Approves a change that the second person has seen, as it was shown. Of two people approving at
/// once, one is told it was decided already.
pub async fn approve(
    request_id: u64,
    approver: &User,
    seen_hash: &str,
) -> laravel::Result<Result<SupportChangeRequest, ChangeRefusal>> {
    let Some(approver) = current_operator(approver.id).await?.filter(|user| {
        user.support_role
            .is_some_and(|role| role.at_least(SupportRole::Approver))
    }) else {
        return Ok(Err(ChangeRefusal::NotAnApprover));
    };
    let mut request = SupportChangeRequest::find_or_fail(request_id).await?;
    if request.proposer_id == approver.id {
        return Ok(Err(ChangeRefusal::SameAsProposer));
    }
    if let Err(refusal) = decidable(&request).await? {
        if refusal == ChangeRefusal::Expired {
            expire(&mut request).await?;
        }

        return Ok(Err(refusal));
    }
    if request.needs_admin && approver.support_role != Some(SupportRole::Admin) {
        return Ok(Err(ChangeRefusal::NeedsAdmin));
    }
    if request.preview_hash.as_deref() != Some(seen_hash) {
        return Ok(Err(ChangeRefusal::HashChanged));
    }
    if cache::get::<Preview>(&preview_key(request.id)).await?.is_none() {
        return Ok(Err(ChangeRefusal::PreviewGone));
    }

    request.approver_id = Some(approver.id);
    request.decided_at = Some(laravel::now().timestamp());
    if !request.advance(ChangeStatus::Previewed, ChangeStatus::Approved).await? {
        return Ok(Err(ChangeRefusal::AlreadyDecided));
    }
    log(
        &request,
        SupportEventKind::ChangeApproved,
        format!("disetujui oleh pengguna {}", approver.id),
    )
    .await?;
    (ExecuteChange { request_id: request.id }).dispatch().await?;

    Ok(Ok(SupportChangeRequest::find_or_fail(request.id).await?))
}

/// Turns a change down, for a reason, for good.
pub async fn reject(
    request_id: u64,
    approver: &User,
    reason: &str,
) -> laravel::Result<Result<SupportChangeRequest, ChangeRefusal>> {
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > 1_000 {
        invalid!(reason => "Tulis alasan penolakan, paling banyak 1.000 karakter.");
    }
    let Some(approver) = current_operator(approver.id).await?.filter(|user| {
        user.support_role
            .is_some_and(|role| role.at_least(SupportRole::Approver))
    }) else {
        return Ok(Err(ChangeRefusal::NotAnApprover));
    };
    let mut request = SupportChangeRequest::find_or_fail(request_id).await?;
    if request.proposer_id == approver.id {
        return Ok(Err(ChangeRefusal::SameAsProposer));
    }
    if let Err(refusal) = decidable(&request).await?
        && refusal != ChangeRefusal::SessionNotOpen
    {
        if refusal == ChangeRefusal::Expired {
            expire(&mut request).await?;
        }

        return Ok(Err(refusal));
    }

    request.approver_id = Some(approver.id);
    request.decided_at = Some(laravel::now().timestamp());
    request.decision_note = Some(reason.to_owned());
    if !request.advance(ChangeStatus::Previewed, ChangeStatus::Rejected).await? {
        return Ok(Err(ChangeRefusal::AlreadyDecided));
    }
    cache::forget(&preview_key(request.id)).await?;
    log(
        &request,
        SupportEventKind::ChangeRejected,
        format!("ditolak oleh pengguna {}", approver.id),
    )
    .await?;

    Ok(Ok(request))
}

/// Takes a change back, for whoever proposed it, as long as it has not been carried out.
pub async fn cancel(request_id: u64, proposer: &User) -> laravel::Result<bool> {
    let Some(mut request) = SupportChangeRequest::find(request_id).await? else {
        return Ok(false);
    };
    if request.proposer_id != proposer.id {
        return Ok(false);
    }

    for from in [
        ChangeStatus::Proposed,
        ChangeStatus::Previewing,
        ChangeStatus::Previewed,
        ChangeStatus::Approved,
    ] {
        if request.status == from && request.advance(from, ChangeStatus::Cancelled).await? {
            cache::forget(&preview_key(request.id)).await?;
            log(
                &request,
                SupportEventKind::ChangeCancelled,
                "dibatalkan oleh pengusul".to_owned(),
            )
            .await?;

            return Ok(true);
        }
    }

    Ok(false)
}

/// Marks as expired every change whose time has run out before anything was carried out.
pub async fn expire_due() -> laravel::Result<usize> {
    let due = SupportChangeRequest::query()
        .filter(
            SupportChangeRequest::expires_at.le(laravel::now().timestamp())
                & SupportChangeRequest::status.is_in([
                    ChangeStatus::Proposed,
                    ChangeStatus::Previewing,
                    ChangeStatus::Previewed,
                    ChangeStatus::Approved,
                ]),
        )
        .get()
        .await?;
    let mut expired = 0;

    for mut request in due {
        if expire(&mut request).await? {
            expired += 1;
        }
    }

    Ok(expired)
}

/// Why a change cannot be decided about now, if it cannot.
async fn decidable(request: &SupportChangeRequest) -> laravel::Result<Result<(), ChangeRefusal>> {
    match request.status {
        ChangeStatus::Previewed => {}
        ChangeStatus::Proposed | ChangeStatus::Previewing => return Ok(Err(ChangeRefusal::NotPreviewed)),
        ChangeStatus::Failed if request.preview_hash.is_none() => return Ok(Err(ChangeRefusal::NotPreviewed)),
        ChangeStatus::Expired => return Ok(Err(ChangeRefusal::Expired)),
        _ => return Ok(Err(ChangeRefusal::AlreadyDecided)),
    }
    if request.is_stale() {
        return Ok(Err(ChangeRefusal::Expired));
    }
    let session = SupportSession::find_or_fail(request.session_id).await?;
    if executor::unusable(&session).await?.is_some() {
        return Ok(Err(ChangeRefusal::SessionNotOpen));
    }

    Ok(Ok(()))
}

async fn expire(request: &mut SupportChangeRequest) -> laravel::Result<bool> {
    let from = request.status;
    if !from.can_move_to(ChangeStatus::Expired) || !request.advance(from, ChangeStatus::Expired).await? {
        return Ok(false);
    }
    cache::forget(&preview_key(request.id)).await?;
    log(request, SupportEventKind::ChangeFailed, "usul kedaluwarsa".to_owned()).await?;

    Ok(true)
}

/// What a failure code says, in words, for the pages. The code is all the request keeps.
pub fn explain(code: &str) -> &'static str {
    match code {
        "hasil_berbeda" => {
            "Hasil eksekusi tidak sama dengan pratinjau yang disetujui, jadi dibatalkan tanpa mengubah data."
        }
        "terlalu_banyak_baris" => "Perubahan mengenai lebih dari 10.000 baris; ditolak berapa pun yang menyetujui.",
        "tanpa_baris" => "Perubahan tidak mengenai satu baris pun.",
        "peran_dicabut" => "Peran dukungan pemohon atau penyetuju sudah dicabut sebelum perubahan dijalankan.",
        "sesi_berakhir" => "Sesi dukungan induk sudah ditutup atau berakhir.",
        "kedaluwarsa" => "Usul kedaluwarsa sebelum dijalankan.",
        "ditolak_penjaga" => "Penjaga pernyataan menolak usul ini.",
        "ditolak_database" => "Database menolak perubahan itu (hak, aturan data, atau pemicu di tabel).",
        "waktu_habis" => "Perubahan melewati batas 15 detik dan dibatalkan.",
        "kunci" => "Perubahan menunggu kunci lebih dari 5 detik dan dibatalkan.",
        "data_berubah" => "Baris yang dituju diubah pihak lain saat perubahan dijalankan, jadi dibatalkan.",
        "tanpa_login_tulis" => "Proses ini tidak punya login tulis dukungan.",
        "koneksi" => "Koneksi ke database tenant tidak tersedia.",
        "cache_tidak_aman" => "Pratinjau tidak tersedia. Minta pengusul membuat ulang usulnya.",
        "commit_tidak_pasti" => {
            "Koneksi terputus saat commit: perubahan mungkin sudah tersimpan. Periksa catatan dukungan di database tenant sebelum mengusulkan ulang."
        }
        "antrean_gagal" => "Usul tidak bisa diantrekan.",
        _ => "Perubahan gagal dijalankan karena galat di server.",
    }
}

async fn log(request: &SupportChangeRequest, kind: SupportEventKind, detail: String) -> laravel::Result<()> {
    create!(SupportEvent {
        session_id: request.session_id,
        kind: kind,
        detail: Some(detail),
        change_request_id: Some(request.id),
    })
    .await?;

    Ok(())
}

// ---- what the worker does ----

/// Why a change did not go on, as a code the request keeps and words for the log. The words quote
/// nothing of the tenant's.
struct Stop {
    code: &'static str,
    message: String,
}

fn stop(code: &'static str, message: &str) -> Stop {
    Stop {
        code,
        message: message.to_owned(),
    }
}

/// Rehearses a change: runs it as the write role, notes what it would do, and undoes it.
pub async fn dry_run(request_id: u64) -> laravel::Result<()> {
    let mut request = SupportChangeRequest::find_or_fail(request_id).await?;
    if !request
        .advance(ChangeStatus::Proposed, ChangeStatus::Previewing)
        .await?
    {
        return Ok(());
    }

    match rehearse(&request).await {
        Ok(outcome) => {
            request.rows_planned = Some(i32::try_from(outcome.rows).unwrap_or(i32::MAX));
            request.preview_hash = Some(outcome.hash.clone());
            request.needs_admin = outcome.rows > ADMIN_ABOVE;
            if !request
                .advance(ChangeStatus::Previewing, ChangeStatus::Previewed)
                .await?
            {
                cache::forget(&preview_key(request.id)).await?;

                return Ok(());
            }
            log(
                &request,
                SupportEventKind::ChangePreviewed,
                format!("{} baris, hash {}", outcome.rows, outcome.hash),
            )
            .await?;
        }
        Err(reason) => fail(&mut request, ChangeStatus::Previewing, reason).await?,
    }

    Ok(())
}

async fn rehearse(request: &SupportChangeRequest) -> Result<Outcome, Stop> {
    let (_, tenant, plan) = ready(request).await?;
    let outcome = apply(&tenant, &plan, &Intent::Rehearse).await?;

    let preview = Preview {
        table: plan.table.clone(),
        kind: plan.kind,
        rows: outcome.rows,
        columns: outcome.columns.clone(),
        hidden: hidden_columns(&plan.table),
        before: shown(&outcome.before, false),
        after: shown(&outcome.after, plan.kind == ChangeKind::Insert),
        needs_admin: outcome.rows > ADMIN_ABOVE,
        hash: outcome.hash.clone(),
    };
    store(request.id, &preview).await?;

    Ok(outcome)
}

/// What has to hold before a change is rehearsed or carried out, and what it is made of.
async fn ready(request: &SupportChangeRequest) -> Result<(SupportSession, Tenant, WritePlan), Stop> {
    let internal = |error: laravel::Error| {
        laravel::report(error);

        stop("galat_server", "Perubahan tidak bisa diproses karena galat di server.")
    };

    if current_operator(request.proposer_id).await.map_err(internal)?.is_none() {
        return Err(stop("peran_dicabut", "Peran dukungan pemohon sudah tidak berlaku."));
    }
    if request.is_stale() {
        return Err(stop("kedaluwarsa", "Usul sudah kedaluwarsa."));
    }
    let session = SupportSession::find_or_fail(request.session_id)
        .await
        .map_err(internal)?;
    if let Some(reason) = executor::unusable(&session).await.map_err(internal)? {
        return Err(Stop {
            code: "sesi_berakhir",
            message: reason.to_owned(),
        });
    }
    let tenant = Tenant::find_or_fail(session.tenant_id).await.map_err(internal)?;
    let plan = guard::accept_write(&request.sql).map_err(|refusal| Stop {
        code: "ditolak_penjaga",
        message: refusal.message().to_owned(),
    })?;
    if plan.kind != request.kind || plan.table != request.table_name {
        return Err(stop("ditolak_penjaga", "Usul tidak sama dengan yang dinilai penjaga."));
    }

    Ok((session, tenant, plan))
}

async fn fail(request: &mut SupportChangeRequest, from: ChangeStatus, reason: Stop) -> laravel::Result<()> {
    request.failure = Some(reason.code.to_owned());
    if !request.advance(from, ChangeStatus::Failed).await? {
        return Ok(());
    }
    cache::forget(&preview_key(request.id)).await?;

    log(
        request,
        SupportEventKind::ChangeFailed,
        format!("{}: {}", reason.code, reason.message),
    )
    .await
}

/// Keeps what a change was shown to do, for the people who decide, where the database of the
/// platform does not hold it. A cache that lives in that database is refused.
async fn store(request_id: u64, preview: &Preview) -> Result<(), Stop> {
    if !executor::kept_outside_the_database() {
        return Err(stop(
            "cache_tidak_aman",
            "Tempat penyimpanan sementara pratinjau tidak aman; pratinjau tidak disimpan.",
        ));
    }

    cache::put(&preview_key(request_id), preview, LIFETIME_HOURS.hours())
        .await
        .map_err(|error| {
            laravel::report(error);

            stop("galat_server", "Pratinjau tidak bisa disimpan sementara.")
        })
}

fn hidden_columns(table: &str) -> Vec<String> {
    registry("hrms")
        .iter()
        .find(|spec| spec.table == table)
        .map(|spec| spec.sensitive.iter().map(|column| (*column).to_owned()).collect())
        .unwrap_or_default()
}

/// The first rows, for display: cells cut short, and the ids of rows that do not exist yet unsaid.
fn shown(rows: &[Vec<Option<String>>], hide_id: bool) -> Vec<Vec<Option<String>>> {
    rows.iter()
        .take(PREVIEW_ROWS)
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(index, cell)| {
                    if hide_id && index == 0 {
                        None
                    } else {
                        cell.as_ref().map(|text| text.chars().take(LONGEST_CELL).collect())
                    }
                })
                .collect()
        })
        .collect()
}

// ---- running a change in a transaction ----

struct Outcome {
    rows: usize,
    columns: Vec<String>,
    before: Vec<Vec<Option<String>>>,
    after: Vec<Vec<Option<String>>>,
    hash: String,
    took_ms: i32,
}

/// What the transaction is for: to be undone, or to be kept if it comes out as shown.
enum Intent<'a> {
    Rehearse,
    Commit {
        request: &'a SupportChangeRequest,
        session: &'a SupportSession,
    },
}

/// Runs the change in a transaction as the write role. A rehearsal is undone whatever happened. A
/// commit is kept only when its hash and its rows are those that were approved, and when, at the
/// last moment before keeping it, the people and the session it depends on are still in order.
async fn apply(tenant: &Tenant, plan: &WritePlan, intent: &Intent<'_>) -> Result<Outcome, Stop> {
    if laravel::config()
        .section::<crate::config::tenancy::Tenancy>()
        .login_url("rw")
        .is_none()
    {
        return Err(stop(
            "tanpa_login_tulis",
            "Proses ini tidak punya login tulis dukungan, jadi perubahan tidak bisa dijalankan.",
        ));
    }
    let unavailable = |error: laravel::Error| {
        laravel::report(error);

        stop("koneksi", "Koneksi dukungan ke database tenant tidak tersedia.")
    };
    let role = tenancy::role_name(tenant, "support_rw").map_err(|error| unavailable(error.into()))?;
    let connection = tenancy::support_write_connection(tenant).map_err(unavailable)?;
    let outcome = apply_on(&connection, &role, plan, intent).await;
    connection.close().await;

    outcome
}

async fn apply_on(
    connection: &AnyConnection,
    role: &str,
    plan: &WritePlan,
    intent: &Intent<'_>,
) -> Result<Outcome, Stop> {
    let AnyConnection::Postgres(connection) = connection else {
        return Err(stop("koneksi", "Koneksi dukungan ke database tenant tidak tersedia."));
    };
    let mut tx = connection.begin().await.map_err(|error| described(&error))?;
    let outcome = async {
        let mut native = tx.native().await.map_err(|error| described(&error))?;

        transact(&mut native, role, plan, intent).await
    }
    .await;

    match (&outcome, intent) {
        (Ok(_), Intent::Commit { .. }) => {
            // A connection that breaks while committing leaves it unknown whether it was kept: the
            // tenant's own log entry, written in the same transaction, says.
            if let Err(error) = tx.commit().await {
                laravel::report(error);

                return Err(stop(
                    "commit_tidak_pasti",
                    "Koneksi terputus saat commit; perubahan mungkin sudah tersimpan. Periksa catatan dukungan di database tenant sebelum mengusulkan ulang.",
                ));
            }
        }
        // Nothing is kept unless it was meant to be, and everything that went wrong is undone.
        _ => {
            let _ = tx.rollback().await;
        }
    }

    outcome
}

/// What the database said, when it reaches us through the framework's own error.
fn described(error: &laravel::Error) -> Stop {
    match error.downcast_ref::<sqlx::Error>() {
        Some(error) => describe(error),
        None => stop("koneksi", "Koneksi dukungan ke database tenant tidak tersedia."),
    }
}

async fn transact(
    native: &mut sqlx::PgConnection,
    role: &str,
    plan: &WritePlan,
    intent: &Intent<'_>,
) -> Result<Outcome, Stop> {
    // `SET ROLE` takes nothing of the role's own settings, so everything is set here, for this
    // transaction alone. The first line must come before anything else is asked of the server: a
    // snapshot that holds still is what lets "before" and "after" be of the same rows.
    for setting in [
        "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ".to_owned(),
        format!(r#"SET LOCAL ROLE "{role}""#),
        "SET LOCAL search_path TO pg_catalog, hrms".to_owned(),
        format!("SET LOCAL statement_timeout = '{STATEMENT_TIMEOUT}'"),
        format!("SET LOCAL lock_timeout = '{LOCK_TIMEOUT}'"),
        format!("SET LOCAL idle_in_transaction_session_timeout = '{IDLE_TIMEOUT}'"),
        "SET LOCAL TIME ZONE 'UTC'".to_owned(),
    ] {
        sqlx::query(AssertSqlSafe(setting))
            .execute(&mut *native)
            .await
            .map_err(|error| describe(&error))?;
    }
    let acting: String = sqlx::query_scalar("SELECT current_user::text")
        .fetch_one(&mut *native)
        .await
        .map_err(|error| describe(&error))?;
    if acting != role {
        return Err(stop(
            "peran_salah",
            "Sesi tidak berjalan sebagai role tulis yang semestinya; dihentikan.",
        ));
    }

    let started = Instant::now();
    let columns: Vec<String> = open_columns(&plan.table)
        .ok_or_else(|| stop("ditolak_penjaga", "Tabel itu tidak boleh diubah lewat usul perubahan."))?
        .into_iter()
        .map(str::to_owned)
        .collect();
    let before = match &plan.before_sql {
        Some(sql) => text_rows(native, sql, columns.len()).await?,
        None => Vec::new(),
    };
    let (total, after) = changed_rows(native, &plan.run_sql, columns.len()).await?;
    let took_ms = i32::try_from(started.elapsed().as_millis()).unwrap_or(i32::MAX);

    if total > MAX_ROWS {
        return Err(stop(
            "terlalu_banyak_baris",
            "Perubahan itu mengenai lebih dari 10.000 baris, jadi ditolak berapa pun yang menyetujui.",
        ));
    }
    if total == 0 {
        return Err(stop("tanpa_baris", "Perubahan itu tidak mengenai satu baris pun."));
    }
    let outcome = Outcome {
        rows: total,
        hash: hash(plan, &columns, &before, &after),
        columns,
        before,
        after,
        took_ms,
    };

    if let Intent::Commit { request, session } = intent {
        if request.preview_hash.as_deref() != Some(outcome.hash.as_str())
            || request.rows_planned.and_then(|rows| usize::try_from(rows).ok()) != Some(outcome.rows)
        {
            return Err(stop(
                "hasil_berbeda",
                "Hasilnya tidak sama dengan pratinjau yang disetujui, jadi dibatalkan tanpa mengubah apa pun.",
            ));
        }
        // The tenant's own record is written in the transaction that makes the change, so that the
        // change cannot be kept without it.
        let detail = format!(
            "permintaan {}, tiket {}, tabel {}, {}, {} baris, hash {}",
            request.id,
            session.ticket,
            plan.table,
            plan.kind.name(),
            outcome.rows,
            outcome.hash
        );
        record(native, session.id, SupportEventKind::ChangeCommitted, &detail).await?;
        still_in_order(request).await?;
    }

    Ok(outcome)
}

/// One entry in the tenant's own log, written as the login that signed in.
async fn record(
    native: &mut sqlx::PgConnection,
    session_id: u64,
    kind: SupportEventKind,
    detail: &str,
) -> Result<(), Stop> {
    sqlx::query("SELECT core.record_support_event($1, $2, $3)")
        .bind(session_id.to_string())
        .bind(kind.name())
        .bind(detail)
        .execute(native)
        .await
        .map_err(|error| describe(&error))?;

    Ok(())
}

/// What a change depends on, looked at again just before it is kept: the approval is still good,
/// the proposer and the session are still there, and the time has not run out.
async fn still_in_order(request: &SupportChangeRequest) -> Result<(), Stop> {
    let internal = |error: laravel::Error| {
        laravel::report(error);

        stop("galat_server", "Perubahan tidak bisa diproses karena galat di server.")
    };
    let approver = match request.approver_id {
        Some(id) => current_operator(id).await.map_err(internal)?,
        None => None,
    };
    let approver_ok = approver.is_some_and(|user| match user.support_role {
        Some(role) => role.at_least(if request.needs_admin {
            SupportRole::Admin
        } else {
            SupportRole::Approver
        }),
        None => false,
    });
    if !approver_ok || current_operator(request.proposer_id).await.map_err(internal)?.is_none() {
        return Err(stop(
            "peran_dicabut",
            "Peran penyetuju atau pemohon sudah tidak berlaku.",
        ));
    }
    if request.is_stale() {
        return Err(stop("kedaluwarsa", "Usul sudah kedaluwarsa."));
    }
    let session = SupportSession::find_or_fail(request.session_id)
        .await
        .map_err(internal)?;
    if !is_usable(&session) || executor::unusable(&session).await.map_err(internal)?.is_some() {
        return Err(stop(
            "sesi_berakhir",
            "Sesi dukungan induk sudah ditutup atau berakhir.",
        ));
    }

    Ok(())
}

/// Every cell as text, in the order of the columns, for at most one row more than a change may touch.
async fn text_rows(native: &mut sqlx::PgConnection, sql: &str, width: usize) -> Result<Vec<Vec<Option<String>>>, Stop> {
    let list = (0..width)
        .map(|i| format!("t.c{i}::text"))
        .collect::<Vec<_>>()
        .join(", ");
    let names = (0..width).map(|i| format!("c{i}")).collect::<Vec<_>>().join(", ");
    let wrapped = format!("SELECT {list} FROM ({sql}) AS t({names}) LIMIT {}", MAX_ROWS + 1);
    let fetched = sqlx::query(AssertSqlSafe(wrapped))
        .fetch_all(&mut *native)
        .await
        .map_err(|error| describe(&error))?;

    cells(&fetched, 0, width)
}

/// Runs the change, and returns how many rows it touched in all, and the first of them, as text.
async fn changed_rows(
    native: &mut sqlx::PgConnection,
    sql: &str,
    width: usize,
) -> Result<(usize, Vec<Vec<Option<String>>>), Stop> {
    let list = (0..width)
        .map(|i| format!("changed.c{i}::text"))
        .collect::<Vec<_>>()
        .join(", ");
    let names = (0..width).map(|i| format!("c{i}")).collect::<Vec<_>>().join(", ");
    let wrapped = format!(
        "WITH changed ({names}) AS ({sql}) SELECT (count(*) OVER ())::bigint, {list} FROM changed ORDER BY changed.c0 LIMIT {}",
        MAX_ROWS + 1
    );
    let fetched = sqlx::query(AssertSqlSafe(wrapped))
        .fetch_all(&mut *native)
        .await
        .map_err(|error| describe(&error))?;
    let total = match fetched.first() {
        Some(row) => {
            let count: i64 = row.try_get(0).map_err(|error| describe(&error))?;

            usize::try_from(count).unwrap_or(usize::MAX)
        }
        None => 0,
    };

    Ok((total, cells(&fetched, 1, width)?))
}

fn cells(fetched: &[sqlx::postgres::PgRow], offset: usize, width: usize) -> Result<Vec<Vec<Option<String>>>, Stop> {
    fetched
        .iter()
        .map(|row| {
            (0..width)
                .map(|i| row.try_get::<Option<String>, _>(offset + i))
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| describe(&error))
}

/// A hash of the whole outcome of a change: the table, the kind, and every row before and after,
/// with the ids of rows that do not exist yet left out, since a rehearsal uses ids up that the real
/// run then does not get. The rows are put in an order of their own, and written in a form with
/// one reading, so that the same outcome is the same bytes.
fn hash(plan: &WritePlan, columns: &[String], before: &[Vec<Option<String>>], after: &[Vec<Option<String>>]) -> String {
    #[derive(Serialize)]
    struct Canonical<'a> {
        version: u8,
        table: &'a str,
        kind: &'a str,
        columns: &'a [String],
        before: Vec<Vec<Option<String>>>,
        after: Vec<Vec<Option<String>>>,
    }

    let inserted = plan.kind == ChangeKind::Insert;
    let ordered = |rows: &[Vec<Option<String>>]| {
        let mut rows: Vec<Vec<Option<String>>> = rows
            .iter()
            .map(|row| {
                let mut row = row.clone();
                if inserted {
                    row[0] = None;
                }

                row
            })
            .collect();
        if inserted {
            rows.sort();
        } else {
            rows.sort_by_key(|row| {
                let id = row.first().cloned().flatten().unwrap_or_default();

                (id.parse::<i64>().unwrap_or(i64::MAX), id)
            });
        }

        rows
    };
    let canonical = Canonical {
        version: 1,
        table: &plan.table,
        kind: plan.kind.name(),
        columns,
        before: ordered(before),
        after: ordered(after),
    };
    let bytes = serde_json::to_vec(&canonical).unwrap_or_default();

    Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What the database said, as a code and words that hold nothing the tenant stored.
fn describe(error: &sqlx::Error) -> Stop {
    let Some(database) = error.as_database_error() else {
        laravel::report(laravel::Error::msg("a support change failed outside the database"));

        return stop("koneksi", "Koneksi ke database tenant terputus atau gagal.");
    };
    let code = database.code().map(|code| code.into_owned()).unwrap_or_default();

    match code.as_str() {
        "57014" => stop(
            "waktu_habis",
            "Waktu habis: perubahan dihentikan setelah 15 detik (statement timeout).",
        ),
        "55P03" => stop(
            "kunci",
            "Menunggu kunci terlalu lama: dihentikan setelah 5 detik (lock timeout).",
        ),
        "40001" | "40P01" => stop(
            "data_berubah",
            "Baris yang dituju diubah pihak lain saat perubahan dijalankan, jadi dibatalkan.",
        ),
        code if code.starts_with("42") => Stop {
            code: "ditolak_database",
            message: database.message().chars().take(LONGEST_MESSAGE).collect(),
        },
        code => Stop {
            code: "ditolak_database",
            message: format!(
                "Database menolak perubahan itu (kode {code}), mungkin oleh aturan data atau pemicu di tabel; nilainya tidak dicatat."
            ),
        },
    }
}

// ---- carrying a change out ----

/// Carries out an approved change, once. Whatever happens it ends as executed or failed.
pub async fn execute(request_id: u64) -> laravel::Result<()> {
    let mut request = SupportChangeRequest::find_or_fail(request_id).await?;
    if !request.advance(ChangeStatus::Approved, ChangeStatus::Executing).await? {
        return Ok(());
    }

    let started = Instant::now();
    match carry_out(&request).await {
        Ok(outcome) => {
            create!(SupportStatement {
                session_id: request.session_id,
                sql: request.sql.clone(),
                status: StatementStatus::Done,
                row_count: i32::try_from(outcome.rows).ok(),
                duration_ms: Some(outcome.took_ms),
                change_request_id: Some(request.id),
                finished_at: laravel::now().timestamp(),
            })
            .await?;
            request.executed_at = Some(laravel::now().timestamp());
            // The change is kept already; this only says so.
            request.advance(ChangeStatus::Executing, ChangeStatus::Executed).await?;
            cache::forget(&preview_key(request.id)).await?;
            log(
                &request,
                SupportEventKind::ChangeCommitted,
                format!("{} baris, hash {}", outcome.rows, outcome.hash),
            )
            .await?;
            alerts::after_commit(&request, outcome.rows).await;
        }
        Err(reason) => {
            let took = i32::try_from(started.elapsed().as_millis()).unwrap_or(i32::MAX);
            let session = SupportSession::find_or_fail(request.session_id).await?;
            create!(SupportStatement {
                session_id: request.session_id,
                sql: request.sql.clone(),
                status: StatementStatus::Error,
                error: Some(format!("{}: {}", reason.code, reason.message)),
                duration_ms: Some(took),
                change_request_id: Some(request.id),
                finished_at: laravel::now().timestamp(),
            })
            .await?;
            // What may have been kept is not told as failed.
            if reason.code != "commit_tidak_pasti" {
                tell_the_tenant_it_failed(&request, &session, &reason).await;
            }
            fail(&mut request, ChangeStatus::Executing, reason).await?;
        }
    }

    Ok(())
}

async fn carry_out(request: &SupportChangeRequest) -> Result<Outcome, Stop> {
    let (session, tenant, plan) = ready(request).await?;
    still_in_order(request).await?;

    apply(
        &tenant,
        &plan,
        &Intent::Commit {
            request,
            session: &session,
        },
    )
    .await
}

/// The tenant's own log hears of a change that did not happen, as far as it can be told: this is
/// best effort, since what failed may be the very way to the tenant.
async fn tell_the_tenant_it_failed(request: &SupportChangeRequest, session: &SupportSession, reason: &Stop) {
    let detail = format!(
        "permintaan {}, tiket {}, tabel {}, {}, gagal: {}",
        request.id,
        session.ticket,
        request.table_name,
        request.kind.name(),
        reason.code
    );
    let outcome = async {
        let tenant = Tenant::find_or_fail(session.tenant_id).await?;
        let role = tenancy::role_name(&tenant, "support_rw")?;
        let connection = tenancy::support_write_connection(&tenant)?;
        let written = async {
            let mut tx = connection.begin().await?;
            tx.query(AssertSqlSafe(format!(r#"SET LOCAL ROLE "{role}""#)))
                .statement()
                .await?;
            tx.query("SELECT core.record_support_event($1, $2, $3)")
                .bind(session.id.to_string())
                .bind(SupportEventKind::ChangeFailed.name().to_owned())
                .bind(detail)
                .statement()
                .await?;

            tx.commit().await
        }
        .await;
        connection.close().await;

        written
    }
    .await;
    if let Err(error) = outcome {
        laravel::report(error);
    }
}
