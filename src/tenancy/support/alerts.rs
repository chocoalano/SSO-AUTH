//! Who is told, and what, when support staff open a tenant or change its data. The support admins
//! are told what looks wrong; the tenant's owners are told what was done, and not asked.
//!
//! None of this can undo or stop what it is told about: it comes after the fact, and a mail that
//! cannot be sent is put on record instead of failing what already happened. What is said holds the
//! tenant, the table, the number of rows, the ticket and the person, and never a value.

use laravel::cache;
use laravel::mail;
use laravel::prelude::*;

use super::operation_catalog;
use crate::mail::{SupportAlert, SupportChangeNotice};
use crate::models::{
    AuditEvent, Membership, MembershipStatus, OperationRisk, OperationStatus, Role, SupportChangeRequest, SupportMode,
    SupportOperation, SupportOperationApproval, SupportRole, SupportSession, SupportStatement, Tenant, User,
};

/// The hours a tenant's support is assumed to be asked for: the platform does not know a tenant's own.
const WORK_FROM: i8 = 7;
const WORK_UNTIL: i8 = 19;
const ZONE: &str = "Asia/Jakarta";
/// A change of more rows than this is told to the support admins.
const LARGE_CHANGE: usize = 100;
const MOST_SESSIONS_A_DAY: i64 = 3;
const REFUSALS_IN_A_WINDOW: i64 = 5;
const MOST_OPERATIONS_A_DAY: u64 = 3;
const MOST_OPERATION_REFUSALS_AN_HOUR: u64 = 3;

/// A change was kept: the owners hear of it, and the admins if it was large.
pub async fn after_commit(request: &SupportChangeRequest, rows: usize) {
    best_effort(request.session_id, async {
        let session = SupportSession::find_or_fail(request.session_id).await?;
        let tenant = Tenant::find_or_fail(session.tenant_id).await?;
        let operator = User::find_or_fail(session.operator_id).await?;

        if rows > LARGE_CHANGE {
            AuditEvent::record_system(
                &tenant,
                "support_large_change",
                format!("{}: {rows} baris, tiket {}", request.table_name, session.ticket),
            )
            .await?;
            tell_admins(
                "Perubahan data dalam jumlah besar",
                &format!(
                    "Perubahan {rows} baris pada tabel {} di tenant {}, tiket {}, oleh {}.",
                    request.table_name, tenant.name, session.ticket, operator.name
                ),
            )
            .await?;
        }

        tell_owners(
            &tenant,
            Notice {
                what: "Data organisasi Anda diubah oleh tim dukungan",
                table: Some(request.table_name.clone()),
                rows: Some(rows as u64),
                ticket: &session.ticket,
                operator: &operator.name,
            },
        )
        .await
    })
    .await;
}

/// A session was opened, which is odd when it is outside the hours support is asked for or when it
/// is the fourth in a day for one person on one tenant.
pub async fn session_opened(session: &SupportSession) {
    best_effort(session.id, async {
        let tenant = Tenant::find_or_fail(session.tenant_id).await?;
        let operator = User::find_or_fail(session.operator_id).await?;

        if !within_support_hours() {
            AuditEvent::record_system(&tenant, "support_off_hours", format!("tiket {}", session.ticket)).await?;
            tell_admins(
                "Akses dukungan di luar jam dukungan",
                &format!(
                    "{} membuka sesi di tenant {} (tiket {}) di luar 07.00 sampai 19.00 WIB, Senin sampai Jumat.",
                    operator.name, tenant.name, session.ticket
                ),
            )
            .await?;
        }

        let key = format!("support:sessions:{}:{}", session.operator_id, session.tenant_id);
        if cache::increment_or_add(&key, 1, 24.hours()).await? == MOST_SESSIONS_A_DAY + 1 {
            AuditEvent::record_system(&tenant, "support_many_sessions", format!("tiket {}", session.ticket)).await?;
            tell_admins(
                "Banyak sesi dukungan dalam sehari",
                &format!(
                    "{} sudah membuka lebih dari {MOST_SESSIONS_A_DAY} sesi di tenant {} dalam 24 jam.",
                    operator.name, tenant.name
                ),
            )
            .await?;
        }

        Ok(())
    })
    .await;
}

/// The guard turned a statement down. Five in ten minutes from one person is told once.
pub async fn refused(session: &SupportSession) {
    best_effort(session.id, async {
        let key = format!("support:refusals:{}", session.operator_id);
        if cache::increment_or_add(&key, 1, 10.minutes()).await? != REFUSALS_IN_A_WINDOW {
            return Ok(());
        }
        let tenant = Tenant::find_or_fail(session.tenant_id).await?;
        let operator = User::find_or_fail(session.operator_id).await?;
        AuditEvent::record_system(
            &tenant,
            "support_repeated_refusals",
            format!("tiket {}", session.ticket),
        )
        .await?;

        tell_admins(
            "Pernyataan dukungan ditolak berulang kali",
            &format!(
                "{} ditolak penjaga {REFUSALS_IN_A_WINDOW} kali dalam 10 menit di tenant {}, tiket {}.",
                operator.name, tenant.name, session.ticket
            ),
        )
        .await
    })
    .await;
}

/// A named operation ended. The owners hear of one that was done; the admins hear of what looks
/// wrong: a risky one done, more than three in a day by one person on one tenant, and three in an
/// hour that did not go through. Each kind is said once an hour for one person on one tenant.
pub async fn operation_finished(run: &SupportOperation) {
    best_effort_operation(run, async {
        let tenant = Tenant::find_or_fail(run.tenant_id).await?;
        let operator = User::find_or_fail(run.operator_id).await?;
        let label = operation_catalog::find(&run.operation).map_or(run.operation.as_str(), |spec| spec.label);
        // Who agreed to it, when someone had to: what is told about it says so.
        let agreed_by = match run.approver_id {
            Some(id) if run.approval_id.is_some() => User::find(id)
                .await?
                .map(|approver| format!(", disetujui oleh {}", approver.name)),
            _ => None,
        }
        .unwrap_or_default();
        let mine = SupportOperation::operator_id.eq(run.operator_id)
            & SupportOperation::tenant_id.eq(run.tenant_id)
            & SupportOperation::finished_at.is_not_null();

        if run.status == OperationStatus::Succeeded && run.risk == OperationRisk::High && once("high", run).await? {
                AuditEvent::record_system(&tenant, "support_high_risk_operation", format!("tiket {}", run.ticket)).await?;
                tell_admins(
                    "Operasi dukungan berisiko tinggi dijalankan",
                    &format!(
                        "{} menjalankan \"{label}\" di tenant {}, tiket {}{agreed_by}.",
                        operator.name, tenant.name, run.ticket
                    ),
                )
                .await?;
        }

        let in_a_day = SupportOperation::query()
            .filter(mine.clone() & SupportOperation::finished_at.ge(ago(24.hours())))
            .count()
            .await?;
        if in_a_day > MOST_OPERATIONS_A_DAY && once("many", run).await? {
            AuditEvent::record_system(&tenant, "support_many_operations", format!("tiket {}", run.ticket)).await?;
            tell_admins(
                "Banyak operasi dukungan dalam sehari",
                &format!(
                    "{} sudah menjalankan lebih dari {MOST_OPERATIONS_A_DAY} operasi di tenant {} dalam 24 jam.",
                    operator.name, tenant.name
                ),
            )
            .await?;
        }

        let not_through = SupportOperation::query()
            .filter(
                mine & SupportOperation::status.is_in(vec![OperationStatus::Refused, OperationStatus::Failed])
                    & SupportOperation::finished_at.ge(ago(1.hours())),
            )
            .count()
            .await?;
        if not_through >= MOST_OPERATION_REFUSALS_AN_HOUR && once("refused", run).await? {
            AuditEvent::record_system(
                &tenant,
                "support_repeated_operation_refusals",
                format!("tiket {}", run.ticket),
            )
            .await?;
            tell_admins(
                "Operasi dukungan ditolak atau gagal berulang kali",
                &format!(
                    "{} mengalami {MOST_OPERATION_REFUSALS_AN_HOUR} operasi yang ditolak atau gagal dalam satu jam di tenant {}, tiket {}.",
                    operator.name, tenant.name, run.ticket
                ),
            )
            .await?;
        }

        if run.status == OperationStatus::Succeeded {
            tell_owners(
                &tenant,
                Notice {
                    what: &format!(
                        "Tim dukungan menjalankan operasi \"{label}\"{agreed_by} (alasan: {})",
                        run.reason
                    ),
                    table: None,
                    rows: None,
                    ticket: &run.ticket,
                    operator: &operator.name,
                },
            )
            .await?;
        }

        Ok(())
    })
    .await;
}

/// A request for a second person's agreement was made: everyone who may decide about it, but the one who
/// asked, is told that it waits. It names what is asked, for whom and under which ticket, and never the
/// parameters, which the person who decides reads on the page.
pub async fn approval_requested(request: &SupportOperationApproval) {
    best_effort_approval(request, async {
        let tenant = Tenant::find_or_fail(request.tenant_id).await?;
        let requester = User::find_or_fail(request.requester_id).await?;
        let label = operation_catalog::find(&request.operation).map_or(request.operation.as_str(), |spec| spec.label);

        tell_support(
            SupportRole::Approver,
            Some(request.requester_id),
            "Permintaan persetujuan operasi menunggu",
            &format!(
                "{} meminta persetujuan untuk \"{label}\" di tenant {}, tiket {}. Buka antrean persetujuan untuk memeriksa parameternya.",
                requester.name, tenant.name, request.ticket
            ),
        )
        .await
    })
    .await;
}

/// Whether this kind of alert for this person on this tenant has not been said in the last hour.
async fn once(kind: &str, run: &SupportOperation) -> laravel::Result<bool> {
    cache::add(
        &format!("support:operation-alert:{kind}:{}:{}", run.operator_id, run.tenant_id),
        true,
        1.hours(),
    )
    .await
}

fn ago(span: laravel::time::Span) -> laravel::time::Timestamp {
    laravel::now().minus(span).timestamp()
}

/// A session read sensitive columns. The owners hear of it once for the session.
pub async fn unmasked(session: &SupportSession) {
    best_effort(session.id, async {
        if !cache::add(&format!("support:unmasked-told:{}", session.id), true, 2.hours()).await? {
            return Ok(());
        }
        let tenant = Tenant::find_or_fail(session.tenant_id).await?;
        let operator = User::find_or_fail(session.operator_id).await?;

        tell_owners(
            &tenant,
            Notice {
                what: "Tim dukungan membuka data sensitif organisasi Anda",
                table: None,
                rows: None,
                ticket: &session.ticket,
                operator: &operator.name,
            },
        )
        .await
    })
    .await;
}

/// What read-only sessions did since the last summary, told to each tenant's owners once. Returns
/// how many tenants were told.
pub async fn daily_digest() -> laravel::Result<usize> {
    const SINCE: &str = "support:digest:since";
    let since = cache::get::<i64>(SINCE)
        .await?
        .unwrap_or_else(|| laravel::now().minus(24.hours()).timestamp().as_second());
    let sessions = SupportSession::query()
        .filter(SupportSession::mode.eq(SupportMode::Ro) & SupportSession::opened_at.ge(since_timestamp(since)?))
        .get()
        .await?;
    cache::put(SINCE, laravel::now().timestamp().as_second(), 30.days()).await?;

    let mut tenants: Vec<u64> = sessions.iter().map(|session| session.tenant_id).collect();
    tenants.sort_unstable();
    tenants.dedup();
    let mut told = 0;

    for tenant_id in tenants {
        let tenant = Tenant::find_or_fail(tenant_id).await?;
        let theirs: Vec<&SupportSession> = sessions
            .iter()
            .filter(|session| session.tenant_id == tenant_id)
            .collect();
        let mut statements = 0;
        let mut names = Vec::new();
        for session in &theirs {
            statements += SupportStatement::query()
                .filter(SupportStatement::session_id.eq(session.id))
                .count()
                .await?;
            let operator = User::find_or_fail(session.operator_id).await?;
            if !names.contains(&operator.name) {
                names.push(operator.name);
            }
        }

        let outcome = tell_owners(
            &tenant,
            Notice {
                what: &format!(
                    "Ringkasan sesi baca-saja tim dukungan: {} sesi, {statements} pernyataan",
                    theirs.len()
                ),
                table: None,
                rows: None,
                ticket: &theirs
                    .iter()
                    .map(|session| session.ticket.clone())
                    .collect::<Vec<_>>()
                    .join(", "),
                operator: &names.join(", "),
            },
        )
        .await;
        match outcome {
            Ok(()) => told += 1,
            Err(error) => noted_failure(&tenant, error).await,
        }
    }

    Ok(told)
}

fn since_timestamp(seconds: i64) -> laravel::Result<laravel::time::Timestamp> {
    Ok(laravel::time::Timestamp::from_second(seconds)?)
}

fn within_support_hours() -> bool {
    let Ok(local) = laravel::now().in_tz(ZONE) else {
        return true;
    };

    !local.is_weekend() && (WORK_FROM..WORK_UNTIL).contains(&local.hour())
}

struct Notice<'a> {
    what: &'a str,
    table: Option<String>,
    rows: Option<u64>,
    ticket: &'a str,
    operator: &'a str,
}

async fn tell_owners(tenant: &Tenant, notice: Notice<'_>) -> laravel::Result<()> {
    let owners: Vec<Option<u64>> = Membership::query()
        .filter(
            Membership::tenant_id.eq(tenant.id)
                & Membership::role.eq(Role::Owner)
                & Membership::status.eq(MembershipStatus::Active),
        )
        .pluck(Membership::user_id)
        .await?;
    let when = laravel::now()
        .in_tz(ZONE)
        .map(|local| format!("{} WIB", local.format("%d/%m/%Y %H:%M")))
        .unwrap_or_default();

    for user_id in owners.into_iter().flatten() {
        let owner = User::find_or_fail(user_id).await?;
        mail::to(&owner)
            .queue(SupportChangeNotice {
                app_name: laravel::config().app.name.clone(),
                name: owner.name.clone(),
                tenant: tenant.name.clone(),
                what: notice.what.to_owned(),
                table: notice.table.clone(),
                rows: notice.rows,
                ticket: notice.ticket.to_owned(),
                operator: notice.operator.to_owned(),
                when: when.clone(),
            })
            .await?;
    }

    Ok(())
}

async fn tell_admins(headline: &str, detail: &str) -> laravel::Result<()> {
    tell_support(SupportRole::Admin, None, headline, detail).await
}

/// Tells everyone of the team who holds `minimum` or more, but not the one `except`, and not anyone who
/// is suspended.
async fn tell_support(minimum: SupportRole, except: Option<u64>, headline: &str, detail: &str) -> laravel::Result<()> {
    let roles: Vec<SupportRole> = [SupportRole::Operator, SupportRole::Approver, SupportRole::Admin]
        .into_iter()
        .filter(|role| role.at_least(minimum))
        .collect();
    let people = User::query()
        .filter(User::support_role.is_in(roles) & User::suspended_at.is_null())
        .get()
        .await?;

    for person in people.into_iter().filter(|person| Some(person.id) != except) {
        mail::to(&person)
            .queue(SupportAlert {
                app_name: laravel::config().app.name.clone(),
                name: person.name.clone(),
                headline: headline.to_owned(),
                detail: detail.to_owned(),
            })
            .await?;
    }

    Ok(())
}

/// Runs what tells people about something, and keeps a failure of it from reaching what it tells
/// about: the alert is only as important as the thing happening, which has happened.
async fn best_effort(session_id: u64, work: impl Future<Output = laravel::Result<()>>) {
    if let Err(error) = work.await {
        laravel::report(error);
        if let Ok(Some(session)) = SupportSession::find(session_id).await
            && let Ok(Some(tenant)) = Tenant::find(session.tenant_id).await
        {
            let _ = AuditEvent::record_system(&tenant, "support_notice_failed", format!("sesi {session_id}")).await;
        }
    }
}

/// `best_effort` for what has no session.
async fn best_effort_operation(run: &SupportOperation, work: impl Future<Output = laravel::Result<()>>) {
    if let Err(error) = work.await {
        laravel::report(error);
        if let Ok(Some(tenant)) = Tenant::find(run.tenant_id).await {
            let _ = AuditEvent::record_system(&tenant, "support_notice_failed", format!("operasi {}", run.id)).await;
        }
    }
}

/// `best_effort` for a request that waits for a second person.
async fn best_effort_approval(request: &SupportOperationApproval, work: impl Future<Output = laravel::Result<()>>) {
    if let Err(error) = work.await {
        laravel::report(error);
        if let Ok(Some(tenant)) = Tenant::find(request.tenant_id).await {
            let _ =
                AuditEvent::record_system(&tenant, "support_notice_failed", format!("permintaan {}", request.id)).await;
        }
    }
}

async fn noted_failure(tenant: &Tenant, error: laravel::Error) {
    laravel::report(error);
    let _ = AuditEvent::record_system(tenant, "support_notice_failed", "ringkasan harian").await;
}
