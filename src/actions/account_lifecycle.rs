//! Moving an account to another address, and ending it.

use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::invalid;
use laravel::{mail, str, url};

use crate::actions::oauth::fingerprint;
use crate::actions::{access, accounts, applications, panda_orders, panda_refunds, tenants};
use crate::jobs::Notice;
use crate::mail::EmailChangeLink;
use crate::models::{AuditEvent, Membership, MembershipStatus, OauthConnection, Role, Tenant, TenantStatus, User};

/// Sends the link to the new address and a warning to the old one. When the new address is taken,
/// its owner is told instead, and the person asking sees no difference.
pub async fn request_email_change(mut user: User, email: &str) -> laravel::Result<()> {
    let token = str::random(48);
    update!(user {
        pending_email: Some(email.to_owned()),
        email_change_hash: Some(fingerprint(&token)),
        email_change_expires_at: Some(laravel::now().plus(60.minutes()).timestamp()),
    })
    .await?;

    accounts::notify(
        &user,
        "Permintaan ganti email",
        &format!(
            "Ada permintaan memindahkan akun Anda ke {email}. Jika bukan Anda, ganti password sekarang: \
             permintaan itu ikut dibatalkan."
        ),
    )
    .await?;

    match User::first_where(User::email.eq(email)).await? {
        Some(owner) => {
            let key = format!("email-wanted:{}", owner.id);
            if rate_limit::attempt(&key, Limit::per_hour(1)).await?.is_ok() {
                accounts::notify(
                    &owner,
                    "Seseorang mencoba memakai email Anda",
                    "Pemilik akun lain meminta pindah ke alamat email ini. Tidak ada yang berubah.",
                )
                .await?;
            }
        }
        None => {
            mail::to(email)
                .queue(EmailChangeLink {
                    app_name: laravel::config().app.name.clone(),
                    name: user.name.clone(),
                    url: url::to(&format!("/account/email/{token}")),
                })
                .await?;
        }
    }

    Ok(())
}

pub async fn cancel_email_change(user_id: u64) -> laravel::Result<()> {
    update!(User::query().filter(User::id.eq(user_id)) {
        pending_email: None,
        email_change_hash: None,
        email_change_expires_at: None,
    })
    .await?;

    Ok(())
}

pub async fn confirm_email_change(user: User, token: &str, ip: String) -> laravel::Result<()> {
    let is_current = user.email_change_hash.as_deref() == Some(fingerprint(token).as_str())
        && user.email_change_expires_at.is_some_and(|expires| expires.is_future());
    let Some(email) = user.pending_email.clone().filter(|_| is_current) else {
        return Err(laravel::abort(404));
    };
    laravel::abort_if(User::first_where(User::email.eq(&email)).await?.is_some(), 404)?;

    let mut changed = User::find_or_fail(user.id).await?;
    db::transaction(async |_| {
        let memberships = Membership::query()
            .filter(Membership::user_id.eq(Some(changed.id)))
            .get()
            .await?;
        let tenant_ids: Vec<u64> = memberships.iter().map(|membership| membership.tenant_id).collect();
        // An invitation to the new address, in a tenant they are already in, has nothing left to do.
        Membership::query()
            .filter(
                Membership::email.eq(&email) & Membership::user_id.is_null() & Membership::tenant_id.is_in(tenant_ids),
            )
            .delete()
            .await?;
        update!(Membership::query().filter(Membership::user_id.eq(Some(changed.id))) {
            email: email.clone(),
        })
        .await?;

        update!(changed {
            email: email.clone(),
            email_verified_at: laravel::now(),
            pending_email: None,
            email_change_hash: None,
            email_change_expires_at: None,
        })
        .await
    })
    .await?;

    AuditEvent::record(user.id, "email_changed", Some(ip)).await?;
    accounts::notify(
        &user,
        "Email akun diganti",
        &format!("Akun Anda sekarang memakai {email}. Alamat ini tidak bisa dipakai untuk masuk lagi."),
    )
    .await?;
    applications::tell_connected(
        &changed,
        Notice::Updated {
            changed: vec!["email".to_owned()],
        },
    )
    .await
}

/// What deleting the account would do to the tenants the user owns alone.
pub struct DeletionPlan {
    /// Others belong to these, so someone else has to become an owner first.
    pub blocked_by: Vec<Tenant>,
    /// Nobody else belongs to these, so they are suspended along with the account.
    pub closing: Vec<Tenant>,
}

pub async fn deletion_plan(user: &User) -> laravel::Result<DeletionPlan> {
    let owned = Membership::query()
        .with(Membership::tenant)
        .filter(
            Membership::user_id.eq(Some(user.id))
                & Membership::role.eq(Role::Owner)
                & Membership::status.eq(MembershipStatus::Active),
        )
        .get()
        .await?;
    let mut plan = DeletionPlan {
        blocked_by: Vec::new(),
        closing: Vec::new(),
    };

    for membership in owned {
        let others = Membership::query()
            .filter(
                Membership::tenant_id.eq(membership.tenant_id)
                    & Membership::id.ne(membership.id)
                    & Membership::status.ne(MembershipStatus::Invited),
            )
            .get()
            .await?;
        let has_another_owner = others
            .iter()
            .any(|other| other.role == Role::Owner && other.status == MembershipStatus::Active);
        if has_another_owner {
            continue;
        }

        let tenant = Tenant::find_or_fail(membership.tenant_id).await?;
        if others.is_empty() {
            plan.closing.push(tenant);
        } else {
            plan.blocked_by.push(tenant);
        }
    }

    Ok(plan)
}

/// Erases the person. Tenant records stay, without saying who they were.
pub async fn delete(user: User) -> laravel::Result<()> {
    let subject = user.public_id.to_string();
    let email = user.email.clone();
    let keeps_orders = panda_orders::has_paid(&user).await?;
    let connections: Vec<u64> = OauthConnection::query()
        .filter(OauthConnection::user_id.eq(user.id))
        .get()
        .await?
        .iter()
        .map(|connection| connection.oauth_client_id)
        .collect();

    let (closed, unpaid) = db::transaction(async |_| {
        panda_orders::lock_buyer(user.id).await?;
        if panda_refunds::has_open(&user).await? {
            invalid!(account => "Refund lisensi Panda Panel Anda belum selesai. Tunggu uangnya dikirim, atau tarik \
                                 permintaannya dulu.");
        }
        let unpaid = panda_orders::close_of(&user).await?;
        let memberships = Membership::query()
            .filter(Membership::user_id.eq(Some(user.id)))
            .get()
            .await?;
        // Held while deciding, so two owners can't both leave at once.
        for membership in &memberships {
            tenants::lock(&Tenant::find_or_fail(membership.tenant_id).await?).await?;
        }
        let plan = deletion_plan(&user).await?;
        if !plan.blocked_by.is_empty() {
            let names: Vec<&str> = plan.blocked_by.iter().map(|tenant| tenant.name.as_str()).collect();
            invalid!(account => format!(
                "Anda satu-satunya pemilik {}. Jadikan anggota lain pemilik dulu.",
                names.join(", ")
            ));
        }

        for membership in &memberships {
            access::clear(membership.tenant_id, user.id).await?;
            let tenant = Tenant::find_or_fail(membership.tenant_id).await?;
            AuditEvent::record_system(&tenant, "member_account_deleted", "akun dihapus").await?;
        }
        Membership::query()
            .filter(Membership::user_id.eq(Some(user.id)) | Membership::email.eq(&email))
            .delete()
            .await?;
        let mut closed = Vec::new();
        for mut tenant in plan.closing {
            update!(tenant {
                status: TenantStatus::Suspended
            })
            .await?;
            closed.push(tenant);
        }

        update!(AuditEvent::query().filter(AuditEvent::user_id.eq(Some(user.id))) {
            user_id: None,
            ip_address: None,
        })
        .await?;
        update!(AuditEvent::query().filter(AuditEvent::target.eq(Some(email.clone()))) {
            target: Some("(akun dihapus)".to_owned()),
        })
        .await?;
        user.clone().delete().await?;

        Ok((closed, unpaid))
    })
    .await?;
    panda_orders::call_off(&unpaid).await;

    // Closes the tenant databases to logins, on the queue that holds the credentials for it.
    for tenant in &closed {
        tenants::provision(tenant).await?;
    }
    AuditEvent::record(None, "account_deleted", None).await?;
    accounts::notify(
        &user,
        "Akun dihapus",
        &format!(
            "Akun {} Anda dan data pribadi di dalamnya sudah dihapus.{}",
            laravel::config().app.name,
            if keeps_orders {
                " Catatan pembelian Panda Panel, dengan nama dan email Anda, disimpan sebagai bukti transaksi."
            } else {
                ""
            }
        ),
    )
    .await?;
    applications::tell(connections.clone(), &subject, Notice::LoggedOut).await?;
    applications::tell(connections, &subject, Notice::Deleted).await
}
