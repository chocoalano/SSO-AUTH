use laravel::auth::Auth;
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::actions::{social, tenants};
use crate::http::handlers::two_factor_challenges;
use crate::models::{AppAccessGrant, AuditEvent, GrantKind, Membership, MembershipStatus, Role, Tenant, User};

#[laravel::input]
#[validate(anyone)]
pub struct Activation {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(255).message(":Attribute paling banyak :max karakter."),
        label = "nama"
    )]
    name: String,
    #[validate(
        required.message(":Attribute wajib diisi."),
        password.message("Password minimal 8 karakter."),
        confirmed.message("Ulangan password tidak sama."),
        label = "password"
    )]
    password: Password,
}

/// What the link can do for whoever opened it.
#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    /// Nobody has proved this address yet, so the link does.
    Register,
    Login,
    Accept,
    WrongAccount,
    Expired,
}

pub async fn show(auth: Auth<User>, Params(id): Params<u64>, request: Request) -> laravel::Result<Page> {
    let viewer = auth.user().await?;
    let Some((membership, owner)) = invitation(&request, id).await? else {
        return Ok(inertia::render("auth/Activate", props! { state => State::Expired }));
    };
    let tenant = Tenant::find_or_fail(membership.tenant_id).await?;
    let waiting = AppAccessGrant::query()
        .filter(
            AppAccessGrant::membership_id.eq(membership.id)
                & AppAccessGrant::kind.eq(GrantKind::Grant)
                & AppAccessGrant::withdrawn_at.is_null(),
        )
        .order_by(AppAccessGrant::id.desc())
        .first()
        .await?;
    // Signing in comes back here with the signature intact.
    let query = request.full_url().split_once('?').map(|(_, query)| query.to_owned());

    Ok(inertia::render(
        "auth/Activate",
        props! {
            state => state(&membership, owner.as_ref(), viewer.as_ref()),
            membership => membership.id,
            email => membership.email,
            name => waiting.as_ref().map(|grant| grant.name.clone()),
            tenant => tenant.name,
            application => waiting.map(|grant| grant.app_code),
            signIn => format!("/activate/{}/sign-in?{}", membership.id, query.unwrap_or_default()),
        },
    ))
}

pub async fn store(
    auth: Auth<User>,
    session: Session,
    Params(id): Params<u64>,
    form: ValidRequest<Activation>,
) -> laravel::Result<Redirect> {
    let viewer = auth.user().await?;
    let found = invitation(form.request(), id).await?;
    let (membership, owner) = found.or_abort(403)?;
    laravel::abort_unless(
        state(&membership, owner.as_ref(), viewer.as_ref()) == State::Register,
        403,
    )?;

    let password = hash::make(&form.password).await?;
    let (mut user, event) = match owner {
        // Whatever was set up on it before may belong to whoever typed the address in.
        Some(owner) => (social::claim(owner).await?, "password_reset"),
        None => {
            let user = create!(User {
                name: &form.name,
                email: &membership.email,
                email_verified_at: laravel::now(),
            })
            .await?;
            (user, "register")
        }
    };
    update!(user {
        name: form.name.clone(),
        password: Some(password),
    })
    .await?;
    let ip = form.request().ip().to_string();
    AuditEvent::record(user.id, event, Some(ip.clone())).await?;

    let membership = tenants::accept(membership, &user).await?;
    let tenant = Tenant::find_or_fail(membership.tenant_id).await?;
    AuditEvent::record_change(&user, &tenant, "invitation_accepted", &membership.email).await?;
    // Signs them in; where to go from here differs.
    let _ = two_factor_challenges::complete(&auth, &session, &user, false, Some(ip)).await?;

    Ok(Redirect::to("/account").with("status", format!("Akun Anda aktif di {}.", tenant.name)))
}

/// The invitation behind a link that still works, and the account that already has its address.
async fn invitation(request: &Request, id: u64) -> laravel::Result<Option<(Membership, Option<User>)>> {
    if !request.has_valid_signature() {
        return Ok(None);
    }
    let Some(membership) = Membership::find(id)
        .await?
        .filter(|membership| membership.status == MembershipStatus::Invited && membership.role == Role::Employee)
    else {
        return Ok(None);
    };
    let owner = User::first_where(User::email.eq(&membership.email)).await?;

    Ok(Some((membership, owner)))
}

fn state(membership: &Membership, owner: Option<&User>, viewer: Option<&User>) -> State {
    match (owner, viewer) {
        (_, Some(viewer)) if viewer.email != membership.email => State::WrongAccount,
        // A suspended account has to be turned away by signing in, not taken over.
        (Some(owner), None) if owner.email_verified_at.is_some() || owner.is_suspended() => State::Login,
        (Some(owner), Some(_)) if owner.email_verified_at.is_some() => State::Accept,
        _ => State::Register,
    }
}
