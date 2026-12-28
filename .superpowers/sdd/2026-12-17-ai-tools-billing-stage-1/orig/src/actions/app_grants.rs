//! Access an application gives on a tenant's behalf, once the tenant has allowed it to.

use std::collections::BTreeMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str::Uuid;
use laravel::time::{Dates, Timestamp, ToSpan};
use laravel::validation::{Validate, ValidationError};
use laravel::{mail, url};

use crate::actions::access::{self, Level};
use crate::actions::{applications, tenants};
use crate::config::app_access::AppAccess;
use crate::http::handlers::employee_activations;
use crate::mail::{AccessGranted, AppAccessDigest, EmployeeInvitation, TenantInvitation};
use crate::models::{
    AppAccessGrant, AuditEvent, GrantKind, Membership, MembershipStatus, OauthClient, Role, Tenant, TenantApplication,
    User,
};

/// How soon the same person may be mailed an invitation again.
const RESEND_MINUTES: i64 = 10;

#[derive(Debug)]
pub enum GrantOutcome {
    Invited,
    Active { sub: String },
    Refused(String),
    Limited,
}

/// Lets one person into the client's application, inviting them as an employee if they are new.
/// It never makes or changes an admin, a role or a suspended member.
pub async fn grant(
    tenant: &Tenant,
    client: &OauthClient,
    actor: &User,
    email: &str,
    name: &str,
) -> laravel::Result<GrantOutcome> {
    if let Some(reason) = invalid_person(email, name).await? {
        return Ok(GrantOutcome::Refused(reason));
    }
    let code = client.app_code.as_deref().or_abort(403)?;
    let request = Request {
        tenant,
        client,
        actor,
        code,
        email,
        name,
    };

    let (outcome, newly_let_in) = db::transaction(async |_| {
        tenants::lock(tenant).await?;
        let query = Membership::tenant_id.eq(tenant.id) & Membership::email.eq(email);

        match Membership::first_where(query).await? {
            Some(membership) => match membership.status {
                MembershipStatus::Suspended => Ok((
                    GrantOutcome::Refused("Anggota ini sedang ditangguhkan.".to_owned()),
                    None,
                )),
                MembershipStatus::Active => request.open_to_member(membership).await,
                MembershipStatus::Invited => Ok((request.add_to_invitation(membership).await?, None)),
            },
            None => Ok((request.invite().await?, None)),
        }
    })
    .await?;

    // Applications are told only once the access they will ask about is committed.
    if let Some(user_id) = newly_let_in {
        applications::access_changed(tenant, vec![user_id], Some(code)).await?;
    }

    Ok(outcome)
}

/// How an application names the person to shut out.
#[derive(Debug)]
pub enum Who {
    Sub(String),
    Email(String),
}

#[derive(Debug, PartialEq)]
pub enum RevokeOutcome {
    Revoked,
    Nothing,
    Protected,
}

/// Takes the client's application away from one person, leaving their membership and their other
/// applications alone. Owners, admins and the application's admins are left to the console.
pub async fn revoke(
    tenant: &Tenant,
    client: &OauthClient,
    actor: Option<&User>,
    who: Who,
) -> laravel::Result<RevokeOutcome> {
    let code = client.app_code.as_deref().or_abort(403)?;

    let (outcome, shut_out) = db::transaction(async |_| {
        tenants::lock(tenant).await?;
        let Some(membership) = find_member(tenant, &who).await? else {
            return Ok((RevokeOutcome::Nothing, None));
        };
        let held = match membership.user_id {
            Some(user_id) => access::level_of(&access::permissions(tenant.id, user_id, code).await?),
            None => Level::None,
        };
        if membership.role.manages() || held == Level::Admin {
            return Ok((RevokeOutcome::Protected, None));
        }

        let mut waiting = AppAccessGrant::query()
            .filter(
                AppAccessGrant::membership_id.eq(membership.id)
                    & AppAccessGrant::kind.eq(GrantKind::Grant)
                    & AppAccessGrant::applied_at.is_null()
                    & AppAccessGrant::withdrawn_at.is_null(),
            )
            .get()
            .await?;
        let needed_elsewhere = waiting.iter().any(|grant| grant.app_code != code);
        let cancels =
            membership.status == MembershipStatus::Invited && membership.role == Role::Employee && !needed_elsewhere;
        waiting.retain(|grant| grant.app_code == code);
        if !cancels && waiting.is_empty() && held == Level::None {
            return Ok((RevokeOutcome::Nothing, None));
        }

        let name = match membership.user_id {
            Some(user_id) => User::find_or_fail(user_id).await?.name,
            None => waiting
                .first()
                .map_or_else(|| membership.email.clone(), |grant| grant.name.clone()),
        };
        update!(AppAccessGrant::query().filter(
            AppAccessGrant::membership_id.eq(membership.id)
                & AppAccessGrant::app_code.eq(code)
                & AppAccessGrant::kind.eq(GrantKind::Grant)
                & AppAccessGrant::withdrawn_at.is_null()
        ) {
            withdrawn_at: laravel::now()
        })
        .await?;
        create!(AppAccessGrant {
            tenant_id: tenant.id,
            membership_id: Some(membership.id),
            email: membership.email.clone(),
            name: name,
            app_code: code.to_owned(),
            oauth_client_id: client.id,
            kind: GrantKind::Revoke,
            applied_at: Some(laravel::now()),
        })
        .await?;
        audit_revocation(tenant, actor, format!("{} · {code}", membership.email)).await?;

        let shut_out = (held == Level::User).then_some(membership.user_id).flatten();
        if let Some(user_id) = shut_out {
            access::set(tenant.id, user_id, code, Level::None).await?;
        }
        if cancels {
            membership.delete().await?;
        }

        Ok((RevokeOutcome::Revoked, shut_out))
    })
    .await?;

    if let Some(user_id) = shut_out {
        applications::access_changed(tenant, vec![user_id], Some(code)).await?;
    }

    Ok(outcome)
}

async fn find_member(tenant: &Tenant, who: &Who) -> laravel::Result<Option<Membership>> {
    let in_tenant = Membership::tenant_id.eq(tenant.id);

    match who {
        Who::Email(email) => Membership::first_where(in_tenant & Membership::email.eq(email)).await,
        Who::Sub(sub) => match user_by_sub(sub).await? {
            Some(user) => Membership::first_where(in_tenant & Membership::user_id.eq(user.id)).await,
            None => Ok(None),
        },
    }
}

pub async fn user_by_sub(sub: &str) -> laravel::Result<Option<User>> {
    match sub.parse::<Uuid>() {
        Ok(public_id) => User::first_where(User::public_id.eq(public_id)).await,
        Err(_) => Ok(None),
    }
}

/// Nothing proves who the application says pressed the button, so the entry is the system's.
async fn audit_revocation(tenant: &Tenant, actor: Option<&User>, target: String) -> laravel::Result<()> {
    let target = match actor {
        Some(actor) => format!("{target} · menurut aplikasi oleh {}", actor.email),
        None => target,
    };

    AuditEvent::record_system(tenant, "app_access_revoked_by_app", target).await
}

/// What one call asks for, about one person.
struct Request<'a> {
    tenant: &'a Tenant,
    client: &'a OauthClient,
    actor: &'a User,
    code: &'a str,
    email: &'a str,
    name: &'a str,
}

impl Request<'_> {
    async fn open_to_member(&self, membership: Membership) -> laravel::Result<(GrantOutcome, Option<u64>)> {
        let user_id = membership.user_id.or_abort(404)?;
        let user = User::find_or_fail(user_id).await?;
        let active = GrantOutcome::Active {
            sub: user.public_id.to_string(),
        };
        let held = access::permissions(self.tenant.id, user_id, self.code).await?;
        if access::level_of(&held) != Level::None {
            return Ok((active, None));
        }
        if self.is_over_the_limit().await? {
            return Ok((GrantOutcome::Limited, None));
        }

        access::set(self.tenant.id, user_id, self.code, Level::User).await?;
        let mut grant = self.record(&membership, false).await?;
        mail::to(&membership.email)
            .queue(AccessGranted {
                app_name: laravel::config().app.name.clone(),
                tenant: self.tenant.name.clone(),
                application: self.code.to_owned(),
                name: user.name.clone(),
                url: url::to("/account"),
            })
            .await?;
        update!(grant {
            applied_at: laravel::now(),
            notified_at: laravel::now()
        })
        .await?;

        Ok((active, Some(user_id)))
    }

    async fn add_to_invitation(&self, membership: Membership) -> laravel::Result<GrantOutcome> {
        let waiting = AppAccessGrant::query()
            .filter(
                AppAccessGrant::membership_id.eq(membership.id)
                    & AppAccessGrant::app_code.eq(self.code)
                    & AppAccessGrant::kind.eq(GrantKind::Grant)
                    & AppAccessGrant::applied_at.is_null()
                    & AppAccessGrant::withdrawn_at.is_null(),
            )
            .first()
            .await?;
        let mails = !was_mailed_lately(self.tenant.id, self.email).await?;
        if mails && !may_mail(self.tenant).await? {
            return Ok(GrantOutcome::Limited);
        }
        let mut grant = match waiting {
            Some(grant) => grant,
            None if self.is_over_the_limit().await? => return Ok(GrantOutcome::Limited),
            None => self.record(&membership, false).await?,
        };

        if !mails {
            return Ok(GrantOutcome::Invited);
        }
        if membership.role == Role::Employee {
            send_invitation(self.tenant, &membership, &mut grant).await?;
        } else {
            mail::to(&membership.email)
                .queue(TenantInvitation {
                    app_name: laravel::config().app.name.clone(),
                    tenant: self.tenant.name.clone(),
                    url: url::to("/tenants"),
                })
                .await?;
            update!(grant {
                notified_at: laravel::now()
            })
            .await?;
        }
        count_mail(self.tenant).await?;

        Ok(GrantOutcome::Invited)
    }

    async fn invite(&self) -> laravel::Result<GrantOutcome> {
        let mails = !was_mailed_lately(self.tenant.id, self.email).await?;
        if self.is_over_the_limit().await? || mails && !may_mail(self.tenant).await? {
            return Ok(GrantOutcome::Limited);
        }

        let membership = create!(Membership {
            tenant_id: self.tenant.id,
            email: self.email.to_owned(),
            role: Role::Employee,
            status: MembershipStatus::Invited,
        })
        .await?;
        let mut grant = self.record(&membership, true).await?;
        if mails {
            send_invitation(self.tenant, &membership, &mut grant).await?;
            count_mail(self.tenant).await?;
        }

        Ok(GrantOutcome::Invited)
    }

    /// Counted from the records, so taking access away again gives nothing back.
    async fn is_over_the_limit(&self) -> laravel::Result<bool> {
        let today = AppAccessGrant::query()
            .filter(
                AppAccessGrant::tenant_id.eq(self.tenant.id)
                    & AppAccessGrant::kind.eq(GrantKind::Grant)
                    & AppAccessGrant::created_at.gt(laravel::now().minus(24.hours())),
            )
            .count()
            .await?;

        Ok(today >= laravel::config().section::<AppAccess>().daily_limit)
    }

    async fn record(&self, membership: &Membership, created_membership: bool) -> laravel::Result<AppAccessGrant> {
        let grant = create!(AppAccessGrant {
            tenant_id: self.tenant.id,
            membership_id: Some(membership.id),
            email: self.email.to_owned(),
            name: self.name.to_owned(),
            app_code: self.code.to_owned(),
            oauth_client_id: self.client.id,
            actor_user_id: Some(self.actor.id),
            kind: GrantKind::Grant,
            created_membership: created_membership,
        })
        .await?;
        AuditEvent::record_change(
            self.actor,
            self.tenant,
            "app_access_granted_by_app",
            format!("{} · {}", self.email, self.code),
        )
        .await?;

        Ok(grant)
    }
}

#[derive(Validate)]
struct Person {
    #[validate(
        required.message("Email wajib diisi."),
        email.message("Email tidak valid."),
        max_length(255).message("Email paling banyak :max karakter.")
    )]
    email: String,
    #[validate(
        required.message("Nama wajib diisi."),
        max_length(255).message("Nama paling banyak :max karakter.")
    )]
    name: String,
}

/// Why this entry can't be used. One bad entry must not fail the rest of the request.
async fn invalid_person(email: &str, name: &str) -> laravel::Result<Option<String>> {
    let person = Person {
        email: email.to_owned(),
        name: name.to_owned(),
    };

    match person.validate().await {
        Ok(()) => Ok(None),
        Err(ValidationError::Invalid(errors)) => Ok(Some(
            errors
                .errors()
                .into_iter()
                .flat_map(|(_, messages)| messages)
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" "),
        )),
        Err(ValidationError::Failed(error)) => Err(error),
    }
}

async fn was_mailed_lately(tenant_id: u64, email: &str) -> laravel::Result<bool> {
    AppAccessGrant::query()
        .filter(
            AppAccessGrant::tenant_id.eq(tenant_id)
                & AppAccessGrant::email.eq(email)
                & AppAccessGrant::notified_at.gt(laravel::now().minus(RESEND_MINUTES.minutes())),
        )
        .exists()
        .await
}

/// Invitations sent again leave no record, so they are counted here.
fn mail_allowance(tenant: &Tenant) -> (String, Limit) {
    let daily = laravel::config().section::<AppAccess>().daily_limit;

    (
        format!("app-access-mail:{}", tenant.id),
        Limit::per_day(u32::try_from(daily).unwrap_or(u32::MAX)),
    )
}

async fn may_mail(tenant: &Tenant) -> laravel::Result<bool> {
    let (key, limit) = mail_allowance(tenant);

    Ok(rate_limit::check(&key, limit).await?.is_ok())
}

async fn count_mail(tenant: &Tenant) -> laravel::Result<()> {
    let (key, limit) = mail_allowance(tenant);
    rate_limit::hit(&key, limit).await?;

    Ok(())
}

/// Gives what was waiting for this invitation to be accepted. What the tenant no longer allows is
/// dropped.
pub async fn apply_pending(membership: &Membership) -> laravel::Result<()> {
    let Some(user_id) = membership.user_id else {
        return Ok(());
    };
    let waiting = AppAccessGrant::query()
        .filter(
            AppAccessGrant::membership_id.eq(membership.id)
                & AppAccessGrant::kind.eq(GrantKind::Grant)
                & AppAccessGrant::applied_at.is_null()
                & AppAccessGrant::withdrawn_at.is_null(),
        )
        .get()
        .await?;
    if waiting.is_empty() {
        return Ok(());
    }
    let tenant = Tenant::find_or_fail(membership.tenant_id).await?;

    for mut grant in waiting {
        if !is_managed(tenant.id, &grant.app_code).await? {
            update!(grant {
                withdrawn_at: laravel::now()
            })
            .await?;
            continue;
        }

        let held = access::permissions(tenant.id, user_id, &grant.app_code).await?;
        if access::level_of(&held) == Level::None {
            access::set(tenant.id, user_id, &grant.app_code, Level::User).await?;
        }
        update!(grant {
            applied_at: laravel::now()
        })
        .await?;
        applications::access_changed(&tenant, vec![user_id], Some(&grant.app_code)).await?;
    }

    Ok(())
}

/// Mails the employee the link that activates their account.
pub async fn send_invitation(
    tenant: &Tenant,
    membership: &Membership,
    grant: &mut AppAccessGrant,
) -> laravel::Result<()> {
    let url = url::temporary_signed_route(employee_activations::show, 7.days(), membership.id)?;

    mail::to(&membership.email)
        .queue(EmployeeInvitation {
            app_name: laravel::config().app.name.clone(),
            tenant: tenant.name.clone(),
            application: grant.app_code.clone(),
            name: grant.name.clone(),
            url,
        })
        .await?;
    update!(grant {
        notified_at: laravel::now()
    })
    .await?;

    Ok(())
}

/// Whether the tenant has the application and lets it manage access.
pub async fn is_managed(tenant_id: u64, app_code: &str) -> laravel::Result<bool> {
    TenantApplication::query()
        .filter(
            TenantApplication::tenant_id.eq(tenant_id)
                & TenantApplication::app_code.eq(app_code)
                & TenantApplication::disabled_at.is_null()
                & TenantApplication::manages_access.eq(true),
        )
        .exists()
        .await
}

/// Tells each tenant's owners and admins, once, what applications did to people's access.
pub async fn report() -> laravel::Result<()> {
    let unreported = AppAccessGrant::query()
        .filter(AppAccessGrant::reported_at.is_null())
        .get()
        .await?;
    let mut batches: BTreeMap<(u64, String), Vec<AppAccessGrant>> = BTreeMap::new();
    for record in unreported {
        batches
            .entry((record.tenant_id, record.app_code.clone()))
            .or_default()
            .push(record);
    }

    for ((tenant_id, code), records) in batches {
        let tenant = Tenant::find_or_fail(tenant_id).await?;
        db::transaction(async |_| send_digest(&tenant, &code, &records).await).await?;
    }

    Ok(())
}

async fn send_digest(tenant: &Tenant, code: &str, records: &[AppAccessGrant]) -> laravel::Result<()> {
    let count = |kind| records.iter().filter(|record| record.kind == kind).count() as u64;
    let managers: Vec<Option<u64>> = Membership::query()
        .filter(
            Membership::tenant_id.eq(tenant.id)
                & Membership::role.is_in(vec![Role::Owner, Role::Admin])
                & Membership::status.eq(MembershipStatus::Active),
        )
        .pluck(Membership::user_id)
        .await?;

    for user_id in managers.into_iter().flatten() {
        let manager = User::find_or_fail(user_id).await?;
        mail::to(&manager)
            .queue(AppAccessDigest {
                app_name: laravel::config().app.name.clone(),
                tenant: tenant.name.clone(),
                application: code.to_owned(),
                granted: count(GrantKind::Grant),
                revoked: count(GrantKind::Revoke),
                url: url::to(&format!("/t/{}/audit", tenant.slug)),
            })
            .await?;
    }
    update!(
        AppAccessGrant::query().filter(AppAccessGrant::id.is_in(records.iter().map(|r| r.id).collect::<Vec<_>>())) {
            reported_at: laravel::now()
        }
    )
    .await?;

    Ok(())
}

/// Undoes what a client gave since a moment, for when its secret or its server was taken. It does
/// not ask whether the tenant still allows the client, and leaves admins to their managers.
pub async fn withdraw_since(client: &OauthClient, since: Timestamp, dry_run: bool) -> laravel::Result<Vec<String>> {
    let records = AppAccessGrant::query()
        .filter(
            AppAccessGrant::oauth_client_id.eq(client.id)
                & AppAccessGrant::kind.eq(GrantKind::Grant)
                & AppAccessGrant::created_at.ge(since),
        )
        .order_by(AppAccessGrant::id.asc())
        .get()
        .await?;
    let mut people: BTreeMap<(u64, u64, String), Vec<AppAccessGrant>> = BTreeMap::new();
    for record in records {
        // Without a membership there is nothing left to take.
        if let Some(membership_id) = record.membership_id {
            people
                .entry((record.tenant_id, membership_id, record.app_code.clone()))
                .or_default()
                .push(record);
        }
    }

    let mut lines = Vec::new();
    for ((tenant_id, membership_id, code), records) in people {
        let tenant = Tenant::find_or_fail(tenant_id).await?;
        let (line, shut_out) = db::transaction(async |_| {
            tenants::lock(&tenant).await?;
            let Some(membership) = Membership::find(membership_id).await? else {
                return Ok((None, None));
            };

            withdraw(&tenant, membership, &code, &records, dry_run).await
        })
        .await?;

        lines.extend(line);
        if let Some(user_id) = shut_out {
            applications::access_changed(&tenant, vec![user_id], Some(&code)).await?;
        }
    }

    Ok(lines)
}

/// One person's share of a clean-up: what to say about it, and whom to sign out.
async fn withdraw(
    tenant: &Tenant,
    membership: Membership,
    code: &str,
    records: &[AppAccessGrant],
    dry_run: bool,
) -> laravel::Result<(Option<String>, Option<u64>)> {
    let who = format!("{} · {code} · {}", membership.email, tenant.name);
    let standing: Vec<u64> = records
        .iter()
        .filter(|record| record.withdrawn_at.is_none())
        .map(|record| record.id)
        .collect();
    let made_here = records.iter().any(|record| record.created_membership);
    let every_app = match membership.user_id {
        Some(user_id) => access::of_members(tenant.id, vec![user_id])
            .await?
            .remove(&user_id)
            .unwrap_or_default(),
        None => access::Access::new(),
    };
    let held = every_app.get(code).copied().unwrap_or(Level::None);

    if membership.role.manages() || held == Level::Admin {
        let line = (!standing.is_empty()).then(|| format!("{who}: dilewati, sekarang admin"));
        return Ok((line, None));
    }

    let is_employee = membership.role == Role::Employee;
    let takes_access = held == Level::User
        && records
            .iter()
            .any(|r| r.applied_at.is_some() && r.withdrawn_at.is_none());
    let deletes = is_employee
        && made_here
        && match membership.status {
            // An invitation someone else also asked for stays.
            MembershipStatus::Invited => {
                !AppAccessGrant::query()
                    .filter(
                        AppAccessGrant::membership_id.eq(membership.id)
                            & AppAccessGrant::kind.eq(GrantKind::Grant)
                            & AppAccessGrant::withdrawn_at.is_null()
                            & AppAccessGrant::id.is_not_in(standing.clone()),
                    )
                    .exists()
                    .await?
            }
            MembershipStatus::Active => every_app
                .iter()
                .all(|(other, level)| *level == Level::None || (other == code && takes_access)),
            // Deleting would forget the suspension.
            MembershipStatus::Suspended => false,
        };
    let withdraws_waiting = membership.status == MembershipStatus::Invited && !standing.is_empty();
    let done = match (deletes, takes_access, withdraws_waiting) {
        (true, _, _) if membership.status == MembershipStatus::Invited => "undangan dibatalkan",
        (true, _, _) => "akses dicabut, keanggotaan dihapus",
        (false, true, _) => "akses dicabut",
        (false, false, true) => "akses yang menunggu ditarik",
        (false, false, false) => return Ok((None, None)),
    };
    let shut_out = membership.user_id.filter(|_| takes_access && !dry_run);

    if !dry_run {
        update!(AppAccessGrant::query().filter(AppAccessGrant::id.is_in(standing)) {
            withdrawn_at: laravel::now()
        })
        .await?;
        if let Some(user_id) = shut_out {
            access::set(tenant.id, user_id, code, Level::None).await?;
        }
        AuditEvent::record_system(
            tenant,
            "app_access_withdrawn_by_operator",
            format!("{} · {code}", membership.email),
        )
        .await?;
        if deletes {
            membership.delete().await?;
        }
    }

    Ok((Some(format!("{who}: {done}")), shut_out))
}
