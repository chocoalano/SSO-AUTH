use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use serde_json::{Value, json};

use crate::actions::{panda_orders, panda_refunds, platform};
use crate::http::handlers::superadmin::billing::revenue_per_month;
use crate::http::handlers::superadmin::{deliveries_per_day, event_rows, events_per_day, shell, tally};
use crate::models::{
    AuditEvent, NotificationDelivery, OauthClient, OauthToken, PandaOrder, PandaRefund, SigningKey, Tenant,
    TenantApplication, TenantStatus, User,
};
use crate::support::catalog::Catalog;

pub async fn show(Authenticated(admin): Authenticated<User>, session: Session) -> laravel::Result<Page> {
    let month = laravel::now().minus(30_i64.days()).timestamp();
    let users = User::query().count().await?;
    let statuses: Vec<TenantStatus> = Tenant::query().pluck(Tenant::status).await?;
    let counted = |wanted| statuses.iter().filter(|status| **status == wanted).count();
    let clients = OauthClient::query().count().await?;
    let disabled = OauthClient::query()
        .filter(OauthClient::disabled_at.is_not_null())
        .count()
        .await?;
    let sessions = OauthToken::query()
        .filter(OauthToken::revoked_at.is_null() & OauthToken::refresh_expires_at.gt(laravel::now()))
        .count()
        .await?;

    let stats = json!({
        "users": users,
        "newUsers": User::query().filter(User::created_at.gt(month)).count().await?,
        "protectedUsers": User::query().filter(User::two_factor_confirmed_at.is_not_null()).count().await?,
        "tenants": statuses.len(),
        "activeTenants": counted(TenantStatus::Active),
        "clients": clients,
        "disabledClients": disabled,
        "sessions": sessions,
    });
    let tenant_status: Vec<Value> = [
        TenantStatus::Active,
        TenantStatus::Provisioning,
        TenantStatus::Requested,
        TenantStatus::Failed,
        TenantStatus::Suspended,
    ]
    .into_iter()
    .map(|status| json!({ "status": status, "count": counted(status) }))
    .collect();

    let using: Vec<String> = TenantApplication::query()
        .filter(TenantApplication::disabled_at.is_null())
        .pluck(TenantApplication::app_code)
        .await?;
    let using = tally(using);
    let catalog = Catalog::load().await?;
    let mut adoption: Vec<(usize, Value)> = catalog
        .all()
        .iter()
        .filter(|app| !app.is_retired() || using.contains_key(&app.code))
        .map(|app| {
            let tenants = using.get(&app.code).copied().unwrap_or_default();

            (
                tenants,
                json!({ "code": app.code, "area": app.area, "tenants": tenants }),
            )
        })
        .collect();
    // The most used first; the catalog's order breaks ties.
    adoption.sort_by_key(|(tenants, _)| std::cmp::Reverse(*tenants));

    let since = (laravel::now().minus(90_i64.days())).timestamp();
    let recent = AuditEvent::query()
        .order_by(AuditEvent::id.desc())
        .limit(8)
        .get()
        .await?;

    Ok(inertia::render(
        "superadmin/Overview",
        props! {
            admin => shell(&admin, &session),
            stats => stats,
            signIns => events_per_day("login", since).await?,
            registrations => events_per_day("register", since).await?,
            tenantStatus => tenant_status,
            adoption => adoption.into_iter().map(|(_, row)| row).collect::<Vec<_>>(),
            deliveries => deliveries_per_day(None, (laravel::now().minus(14_i64.days())).timestamp()).await?,
            revenue => revenue_per_month().await?,
            attention => attention(counted(TenantStatus::Failed)).await?,
            recent => event_rows(&recent).await?,
        },
    ))
}

/// What is wrong or about to be, most urgent first.
async fn attention(failed_tenants: usize) -> laravel::Result<Vec<Value>> {
    let mut items = Vec::new();
    let mut add = |key: &str, tone: &str, title: String, detail: &str, href: Option<&str>| {
        items.push(json!({ "key": key, "tone": tone, "title": title, "detail": detail, "href": href }));
    };

    if !platform::is_scheduler_running().await? {
        add(
            "scheduler",
            "danger",
            "Scheduler tidak berjalan".to_owned(),
            "Pencadangan, pembersihan, dan penutupan akses kedaluwarsa tidak terjadi. Jalankan schedule:work.",
            None,
        );
    }
    let (failed_jobs, waiting_jobs) = platform::queue_trouble().await?;
    if waiting_jobs > 0 {
        add(
            "queue",
            "danger",
            format!("{waiting_jobs} pekerjaan menunggu lebih dari 10 menit"),
            "Pekerja antrean tampaknya mati. Jalankan queue:work.",
            None,
        );
    }
    if failed_jobs > 0 {
        add(
            "failed-jobs",
            "warning",
            format!("{failed_jobs} pekerjaan antrean gagal"),
            "Periksa dengan queue:failed, ulangi dengan queue:retry.",
            None,
        );
    }
    if failed_tenants > 0 {
        add(
            "tenants",
            "danger",
            format!("{failed_tenants} tenant gagal disiapkan"),
            "Buka tenant untuk melihat sebabnya dan mengulanginya.",
            Some("/superadmin/tenants?status=failed"),
        );
    }
    let refunds = PandaRefund::query().filter(panda_refunds::is_open()).count().await?;
    if refunds > 0 {
        add(
            "panda-refunds",
            "warning",
            format!("{refunds} refund Panda Panel menunggu"),
            "Uangnya perlu dikirim paling lama 7 hari kerja sejak diajukan.",
            Some("/superadmin/panda-licenses"),
        );
    }
    let reviews = PandaOrder::query()
        .filter(panda_orders::awaits_review())
        .count()
        .await?;
    if reviews > 0 {
        add(
            "panda-reviews",
            "danger",
            format!("{reviews} pembayaran Panda Panel perlu ditinjau"),
            "Uangnya masuk atau kembali, tetapi lisensinya tidak bisa disesuaikan otomatis.",
            Some("/superadmin/panda-licenses"),
        );
    }
    let undelivered = NotificationDelivery::query()
        .filter(
            NotificationDelivery::delivered.eq(false)
                & NotificationDelivery::created_at.gt(laravel::now().minus(24_i64.hours()).timestamp()),
        )
        .count()
        .await?;
    if undelivered > 0 {
        add(
            "deliveries",
            "warning",
            format!("{undelivered} pemberitahuan gagal dikirim dalam 24 jam"),
            "Aplikasi penerima mungkin tidak tahu ada perubahan akun.",
            Some("/superadmin/clients"),
        );
    }
    let newest = SigningKey::query()
        .order_by(SigningKey::id.desc())
        .limit(1)
        .get()
        .await?;
    if newest
        .first()
        .is_some_and(|key| key.created_at < (laravel::now().minus(90_i64.days())).timestamp())
    {
        add(
            "key",
            "warning",
            "Kunci tanda tangan sudah lebih dari 90 hari".to_owned(),
            "Ganti secara berkala; token yang sudah terbit tetap sah sehari.",
            Some("/superadmin/security"),
        );
    }
    if User::query().filter(User::superadmin_at.is_not_null()).count().await? < 2 {
        add(
            "admins",
            "info",
            "Hanya ada satu superadmin".to_owned(),
            "Angkat satu lagi lewat terminal agar tidak terkunci bila perangkat hilang.",
            Some("/superadmin/security"),
        );
    }

    Ok(items)
}
