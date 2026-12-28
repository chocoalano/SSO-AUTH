use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::validation::invalid;
use laravel::{mail, url};
use serde_json::{Value, json};

use crate::actions::access::{self, Level};
use crate::actions::{app_grants, applications, billing};
use crate::jobs::ProvisionTenant;
use crate::mail::TenantInvitation;
use crate::models::{
    ApplicationStatus, BusinessApp, Company, Membership, MembershipStatus, OauthClient, Role, Tenant,
    TenantApplication, TenantStatus, User,
};
use crate::support::catalog::Catalog;
use crate::tenancy;

/// Creates the tenant and asks for its database. It is usable once provisioning succeeds.
pub async fn create(owner: &User, name: &str, slug: &str) -> laravel::Result<Tenant> {
    let tenant = db::transaction(async |_| {
        let tenant = create!(Tenant { name: name, slug: slug }).await?;

        create!(Membership {
            tenant_id: tenant.id,
            user_id: Some(owner.id),
            email: owner.email.clone(),
            role: Role::Owner,
            status: MembershipStatus::Active,
        })
        .await?;

        Ok(tenant)
    })
    .await?;

    provision(&tenant).await?;

    Ok(tenant)
}

pub async fn provision(tenant: &Tenant) -> laravel::Result<()> {
    ProvisionTenant { tenant_id: tenant.id }.dispatch().await?;

    Ok(())
}

/// Closes the tenant to its members and applications, keeping its data. The caller still has to
/// reconcile the database logins.
pub async fn close(tenant: &mut Tenant) -> laravel::Result<()> {
    update!(tenant {
        status: TenantStatus::Suspended
    })
    .await?;
    // Before any database work, so a failure there doesn't leave applications uninformed.
    applications::access_changed_for_members(tenant, None).await
}

/// Reopens a suspended tenant. It becomes active only after provisioning has checked it again.
pub async fn reopen(tenant: &mut Tenant) -> laravel::Result<()> {
    if tenant.status == TenantStatus::Suspended {
        update!(tenant {
            status: TenantStatus::Requested
        })
        .await?;
    }

    Ok(())
}

/// Queues another attempt at whatever failed.
pub async fn retry_provisioning(tenant: &Tenant) -> laravel::Result<()> {
    update!(TenantApplication::query().filter(
        TenantApplication::tenant_id.eq(tenant.id)
            & TenantApplication::status.eq(ApplicationStatus::Failed)
            & TenantApplication::disabled_at.is_null()
    ) {
        status: ApplicationStatus::Provisioning,
        error: None,
    })
    .await?;

    provision(tenant).await
}

/// Invites someone by email. Inviting them again resends it with the new role.
pub async fn invite(tenant: &Tenant, email: &str, role: Role) -> laravel::Result<Membership> {
    let email = email.to_lowercase();
    let membership = db::transaction(async |_| {
        lock(tenant).await?;
        let query = Membership::tenant_id.eq(tenant.id) & Membership::email.eq(&email);

        match Membership::first_where(query).await? {
            Some(mut membership) if membership.status == MembershipStatus::Invited => {
                update!(membership { role: role }).await?;

                Ok(membership)
            }
            Some(_) => invalid!(email => "Orang ini sudah menjadi anggota."),
            None => {
                create!(Membership {
                    tenant_id: tenant.id,
                    email: email.clone(),
                    role: role,
                    status: MembershipStatus::Invited,
                })
                .await
            }
        }
    })
    .await?;

    mail::to(&membership.email)
        .queue(TenantInvitation {
            app_name: laravel::config().app.name.clone(),
            tenant: tenant.name.clone(),
            url: url::to("/tenants"),
        })
        .await?;

    Ok(membership)
}

pub async fn accept(mut membership: Membership, user: &User) -> laravel::Result<Membership> {
    let is_theirs = membership.status == MembershipStatus::Invited && membership.email == user.email.to_lowercase();
    laravel::abort_if(!is_theirs, 404)?;

    update!(membership {
        user_id: Some(user.id),
        status: MembershipStatus::Active,
    })
    .await?;

    app_grants::apply_pending(&membership).await?;

    Ok(membership)
}

pub async fn change_role(tenant: &Tenant, mut membership: Membership, role: Role) -> laravel::Result<()> {
    let member: Vec<u64> = membership.user_id.into_iter().collect();
    db::transaction(async |_| {
        lock(tenant).await?;

        if role != Role::Owner {
            keep_an_owner(tenant, membership.id).await?;
        }

        update!(membership { role: role }).await
    })
    .await?;

    applications::access_changed(tenant, member, None).await
}

pub async fn suspend(tenant: &Tenant, mut membership: Membership) -> laravel::Result<()> {
    if membership.status == MembershipStatus::Invited {
        invalid!(member => "Undangan ini belum diterima. Batalkan saja undangannya.");
    }

    let member: Vec<u64> = membership.user_id.into_iter().collect();

    db::transaction(async |_| {
        lock(tenant).await?;
        keep_an_owner(tenant, membership.id).await?;

        update!(membership {
            status: MembershipStatus::Suspended
        })
        .await
    })
    .await?;

    applications::access_changed(tenant, member, None).await
}

pub async fn restore(tenant: &Tenant, mut membership: Membership) -> laravel::Result<()> {
    if membership.status == MembershipStatus::Suspended {
        update!(membership {
            status: MembershipStatus::Active
        })
        .await?;
        applications::access_changed(tenant, membership.user_id.into_iter().collect(), None).await?;
    }

    Ok(())
}

pub async fn remove(tenant: &Tenant, membership: Membership) -> laravel::Result<()> {
    let member: Vec<u64> = membership.user_id.into_iter().collect();

    db::transaction(async |_| {
        lock(tenant).await?;
        keep_an_owner(tenant, membership.id).await?;

        if let Some(user_id) = membership.user_id {
            access::clear(tenant.id, user_id).await?;
        }

        membership.delete().await?;

        Ok(())
    })
    .await?;

    applications::access_changed(tenant, member, None).await
}

/// Asks for the application and any prerequisite that isn't there yet, returning what was added.
pub async fn activate(tenant: &Tenant, code: &str) -> laravel::Result<Vec<String>> {
    let apps = Catalog::load().await?;
    let app = application(&apps, code)?;
    let plan = apps.plan_for(app);
    let unpaid = billing::lapsed(tenant.id, &plan).await?;
    if !unpaid.is_empty() {
        invalid!(application => format!("Bayar dulu langganan {}.", unpaid.join(", ")));
    }

    let activated = db::transaction(async |_| {
        lock(tenant).await?;
        let mut activated = Vec::new();

        for app in &plan {
            let query = TenantApplication::tenant_id.eq(tenant.id) & TenantApplication::app_code.eq(&app.code);

            match TenantApplication::first_where(query).await? {
                Some(existing) if existing.disabled_at.is_none() && existing.status != ApplicationStatus::Failed => {
                    continue;
                }
                Some(mut existing) => {
                    ensure_offered(app, Some(&existing))?;
                    update!(existing {
                        status: ApplicationStatus::Provisioning,
                        error: None,
                        disabled_at: None,
                    })
                    .await?;
                }
                None => {
                    ensure_offered(app, None)?;
                    create!(TenantApplication {
                        tenant_id: tenant.id,
                        app_code: app.code.clone(),
                    })
                    .await?;
                }
            }

            activated.push(app.code.clone());
        }

        // Someone has to be able to open a new application and let the others in.
        let owners: Vec<Option<u64>> = Membership::query()
            .filter(
                Membership::tenant_id.eq(tenant.id)
                    & Membership::role.eq(Role::Owner)
                    & Membership::status.eq(MembershipStatus::Active),
            )
            .pluck(Membership::user_id)
            .await?;

        for owner in owners.into_iter().flatten() {
            for code in &activated {
                access::set(tenant.id, owner, code, Level::Admin).await?;
            }
        }

        Ok(activated)
    })
    .await?;

    if !activated.is_empty() {
        provision(tenant).await?;
    }

    Ok(activated)
}

pub async fn deactivate(tenant: &Tenant, code: &str) -> laravel::Result<()> {
    let apps = Catalog::load().await?;
    let app = application(&apps, code)?;

    db::transaction(async |_| {
        lock(tenant).await?;
        let dependents: Vec<String> = requested_applications(tenant)
            .await?
            .into_iter()
            .filter(|(other, _)| other.requires.contains(&app.code))
            .map(|(other, _)| other.code)
            .collect();

        if !dependents.is_empty() {
            invalid!(application => format!(
                "Nonaktifkan dulu {} yang bergantung pada {}.",
                dependents.join(", "),
                app.code
            ));
        }

        update!(TenantApplication::query().filter(
            TenantApplication::tenant_id.eq(tenant.id)
                & TenantApplication::app_code.eq(&app.code)
                & TenantApplication::disabled_at.is_null()
        ) {
            status: ApplicationStatus::Disabled,
            disabled_at: laravel::now(),
            manages_access: false,
        })
        .await?;

        Ok(())
    })
    .await?;

    applications::access_changed_for_members(tenant, Some(&app.code)).await?;

    // Closes the application's database role.
    provision(tenant).await
}

/// What the tenant has asked for and not disabled, in catalog order, ready or not.
pub async fn requested_applications(tenant: &Tenant) -> laravel::Result<Vec<(BusinessApp, TenantApplication)>> {
    let rows = TenantApplication::query()
        .filter(TenantApplication::tenant_id.eq(tenant.id) & TenantApplication::disabled_at.is_null())
        .get()
        .await?;

    Ok(Catalog::load()
        .await?
        .all()
        .iter()
        .filter_map(|app| {
            let row = rows.iter().find(|row| row.app_code == app.code)?;

            Some((app.clone(), row.clone()))
        })
        .collect())
}

/// The applications that can be used now, in catalog order.
pub async fn active_applications(tenant: &Tenant) -> laravel::Result<Vec<BusinessApp>> {
    Ok(requested_applications(tenant)
        .await?
        .into_iter()
        .filter(|(_, row)| row.status == ApplicationStatus::Active)
        .map(|(app, _)| app)
        .collect())
}

/// The tenant's applications this person may open, each with where it is launched from.
pub async fn launcher(tenant: &Tenant, user: &User) -> laravel::Result<Vec<Value>> {
    let active = active_applications(tenant).await?;
    let clients = OauthClient::query()
        .filter(
            OauthClient::app_code.is_in(active.iter().map(|app| Some(app.code.clone())).collect::<Vec<_>>())
                & OauthClient::disabled_at.is_null(),
        )
        .order_by(OauthClient::id.asc())
        .get()
        .await?;
    let mut launcher = Vec::new();

    for app in &active {
        if access::allows_opening(&access::permissions(tenant.id, user.id, &app.code).await?) {
            let url = clients
                .iter()
                .filter(|client| client.app_code.as_deref() == Some(app.code.as_str()))
                .find_map(|client| client.launch_url.clone());

            launcher.push(json!({ "code": app.code, "area": app.area, "group": app.category, "url": url }));
        }
    }

    Ok(launcher)
}

/// A tenant through which someone may open an application, and what they may do there.
pub struct Granting {
    pub tenant: Tenant,
    pub role: Role,
    /// Judged from everything they hold, so owing money does not demote anyone.
    pub level: Level,
    pub permissions: Vec<String>,
}

/// The tenants through which the user may use an application, with their role and permissions in each.
pub async fn granting(user_id: u64, app_code: &str) -> laravel::Result<Vec<(Tenant, Role, Vec<String>)>> {
    Ok(grants(user_id, app_code, false)
        .await?
        .into_iter()
        .map(|grant| (grant.tenant, grant.role, grant.permissions))
        .collect())
}

/// The same as one of the application's clients sees it. A client with a billing page also lets the
/// people who run a tenant in when it owes money, to pay and for nothing else.
pub async fn granting_to(client: &OauthClient, user_id: u64) -> laravel::Result<Vec<Granting>> {
    match &client.app_code {
        Some(code) => grants(user_id, code, client.billing_page).await,
        None => Ok(Vec::new()),
    }
}

async fn grants(user_id: u64, app_code: &str, billing_page: bool) -> laravel::Result<Vec<Granting>> {
    let memberships = Membership::query()
        .with(Membership::tenant)
        .filter(Membership::user_id.eq(user_id) & Membership::status.eq(MembershipStatus::Active))
        .order_by(Membership::id.asc())
        .get()
        .await?;
    let enabled: Vec<u64> = TenantApplication::query()
        .filter(
            TenantApplication::app_code.eq(app_code)
                & TenantApplication::status.eq(ApplicationStatus::Active)
                & TenantApplication::disabled_at.is_null()
                & TenantApplication::tenant_id.is_in(memberships.iter().map(|m| m.tenant_id).collect::<Vec<_>>()),
        )
        .pluck(TenantApplication::tenant_id)
        .await?;

    let apps = Catalog::load().await?;
    let plan = apps.find(app_code).map(|app| apps.plan_for(app)).unwrap_or_default();
    let may_pay = format!("{}.billing", app_code.to_lowercase());
    let mut granting = Vec::new();

    for membership in memberships {
        if !enabled.contains(&membership.tenant_id) || membership.tenant.status != TenantStatus::Active {
            continue;
        }
        let pays = billing_page && matches!(membership.role, Role::Owner | Role::Admin);
        let lapsed = !billing::lapsed(membership.tenant_id, &plan).await?.is_empty();
        if lapsed && !pays {
            continue;
        }
        let mut permissions = access::permissions(membership.tenant_id, user_id, app_code).await?;
        if !access::allows_opening(&permissions) {
            continue;
        }
        let level = access::level_of(&permissions);
        if lapsed {
            permissions.clear();
        }
        if pays {
            permissions.push(may_pay.clone());
            permissions.sort();
        }
        granting.push(Granting {
            tenant: (*membership.tenant).clone(),
            role: membership.role,
            level,
            permissions,
        });
    }

    Ok(granting)
}

/// Refuses work that needs the tenant's database before there is one.
pub fn ensure_ready(tenant: &Tenant) -> laravel::Result<()> {
    if tenant.status != TenantStatus::Active {
        invalid!(tenant => "Database tenant belum siap.");
    }

    Ok(())
}

pub async fn add_company(tenant: &Tenant, code: &str, name: &str) -> laravel::Result<Company> {
    let tenant = Tenant::find_or_fail(tenant.id).await?;
    ensure_ready(&tenant)?;
    let code = code.to_uppercase();

    tenancy::on_core(&tenant, async || {
        db::transaction(async |_| {
            db::query!("LOCK TABLE companies IN SHARE ROW EXCLUSIVE MODE")
                .statement()
                .await?;

            if Company::first_where(Company::code.eq(&code)).await?.is_some() {
                invalid!(code => "Kode ini sudah dipakai perusahaan lain.");
            }

            create!(Company {
                code: code.clone(),
                name: name,
            })
            .await
        })
        .await
    })
    .await
}

/// A retired application is only for the tenants that have it running.
fn ensure_offered(app: &BusinessApp, row: Option<&TenantApplication>) -> laravel::Result<()> {
    if app.is_retired() && row.is_none_or(|row| row.disabled_at.is_some()) {
        invalid!(application => format!("{} sudah tidak ditawarkan.", app.code));
    }

    Ok(())
}

fn application<'a>(apps: &'a Catalog, code: &str) -> laravel::Result<&'a BusinessApp> {
    let Some(app) = apps.find(code) else {
        invalid!(application => "Aplikasi tidak dikenal.");
    };

    Ok(app)
}

/// Serializes changes whose rules look across the tenant's rows.
pub(crate) async fn lock(tenant: &Tenant) -> laravel::Result<()> {
    db::table("tenants")
        .filter(col("id").eq(tenant.id))
        .lock_for_update()
        .value::<u64>("id")
        .await?;

    Ok(())
}

/// Refuses a change that would take away the tenant's only active owner.
async fn keep_an_owner(tenant: &Tenant, membership_id: u64) -> laravel::Result<()> {
    let owners: Vec<u64> = Membership::query()
        .filter(
            Membership::tenant_id.eq(tenant.id)
                & Membership::role.eq(Role::Owner)
                & Membership::status.eq(MembershipStatus::Active),
        )
        .pluck(Membership::id)
        .await?;

    if owners == [membership_id] {
        invalid!(member => "Tenant harus punya minimal satu pemilik aktif.");
    }

    Ok(())
}
