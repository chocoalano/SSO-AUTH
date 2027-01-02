use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::superadmin;
use crate::http::handlers::{
    account, account_emails, account_passkey_challenges, account_passkeys, account_passwords, app_access_managements,
    audit_events, billing, branches, companies, company_archives, email_verifications, employee_activation_sessions,
    employee_activations, install_plans, invitations, invoice_payments, invoice_status_checks, invoices,
    member_applications, member_suspensions, members, oauth_authorizations, oauth_logouts, oauth_reauthentications,
    openid_configurations, openid_keys, panda, passkey_sessions, password_reset_links, password_resets, recovery_codes,
    registrations, sessions, social_accounts, social_logins, social_registrations, tenant_applications,
    tenant_provisionings, tenants, two_factor_challenges, two_factor_confirmations, two_factors, welcome,
};
use crate::http::middleware::{
    confirm_superadmin_changes, ensure_admins_have_two_factor, ensure_superadmin, ensure_support_role,
    ensure_tenant_member,
};
use crate::models::SupportRole;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    // Not for guests only: signed-in people add providers through the same two addresses.
    route
        .get("/auth/{provider}/redirect", social_logins::create)
        .middleware(Throttle::per_minute(20).bucket("social-redirect"));
    route
        .get("/auth/{provider}/callback", social_logins::show)
        .middleware(Throttle::per_minute(20).bucket("social-callback"));

    // Guests and signed-in people alike: the signed link says who it is for.
    route.get("/activate/{membership}", employee_activations::show);
    route
        .post("/activate/{membership}", employee_activations::store)
        .middleware(Throttle::per_minute(6).bucket("activate"));
    route
        .get("/activate/{membership}/sign-in", employee_activation_sessions::show)
        .middleware(Authenticate);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/register", registrations::create);
        route
            .post("/register", registrations::store)
            .middleware(Throttle::per_minute(6).bucket("register"));
        route.get("/auth/complete", social_registrations::create);
        route
            .post("/auth/complete", social_registrations::store)
            .middleware(Throttle::per_minute(6).bucket("social-complete"));
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
        route
            .get("/login/passkey", passkey_sessions::create)
            .middleware(Throttle::per_minute(20).bucket("passkey-challenge"));
        route
            .post("/login/passkey", passkey_sessions::store)
            .middleware(Throttle::per_minute(10).bucket("passkey-login"));
        route.get("/login/code", two_factor_challenges::create);
        route.post("/login/code", two_factor_challenges::store);
        route.get("/forgot-password", password_reset_links::create);
        route
            .post("/forgot-password", password_reset_links::store)
            .middleware(Throttle::per_minute(6).bucket("forgot-password"));
        route.get("/reset-password/{token}", password_resets::create);
        route
            .post("/reset-password", password_resets::store)
            .middleware(Throttle::per_minute(6).bucket("reset-password"));
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);
        route.get("/verify-email", email_verifications::show);
        route
            .post("/verify-email", email_verifications::store)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", email_verifications::update)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));
        route.get("/account", account::show);
        route.put("/account", account::update);
        route.delete("/account", account::destroy);
        route.put("/account/password", account_passwords::update);
        route.delete("/account/social/{provider}", social_accounts::destroy);
    });

    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/tenants", tenants::index);
            route
                .post("/tenants", tenants::store)
                .middleware(Throttle::per_minute(10).bucket("tenant-create"));
            route.put("/invitations/{membership}", invitations::update);
            route
                .post("/account/email", account_emails::store)
                .middleware(Throttle::per_hour(10).bucket("email-change"));
            route.get("/account/email/{token}", account_emails::update);
            route.delete("/account/email", account_emails::destroy);
            route.post("/account/passkeys/challenge", account_passkey_challenges::store);
            route.post("/account/passkeys", account_passkeys::store);
            route.delete("/account/passkeys/{passkey}", account_passkeys::destroy);
            route
                .post("/account/two-factor", two_factors::store)
                .middleware(Throttle::per_minute(10).bucket("two-factor-setup"));
            route.delete("/account/two-factor", two_factors::destroy);
            route
                .post("/account/two-factor/confirmation", two_factor_confirmations::store)
                .middleware(Throttle::per_minute(6).bucket("two-factor-confirmation"));
            route.post("/account/two-factor/recovery-codes", recovery_codes::store);
        });

    route.get("/panda-panel/terms", panda::terms::show);
    route
        .prefix("/panda-panel")
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(panda_panel);

    route
        .prefix("/t/{tenant:slug}")
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .middleware(ensure_tenant_member)
        .middleware(ensure_admins_have_two_factor)
        .scope_bindings()
        .group(console);

    route
        .prefix("/superadmin")
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .middleware(ensure_superadmin)
        .middleware(confirm_superadmin_changes)
        .group(platform);
    route
        .post(
            "/superadmin/panda-licenses/{panda_license}/key-reveal",
            superadmin::panda_license_key_reveals::store,
        )
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        // Not behind `confirm_superadmin_changes`, which would use up the code it asks for itself.
        .middleware(ensure_superadmin);

    // Support access is the support team's, which being a superadmin does not make anyone part of.
    route
        .prefix("/superadmin")
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .middleware(ensure_support_role(SupportRole::Operator))
        .middleware(confirm_superadmin_changes)
        .group(support);

    route.get("/.well-known/openid-configuration", openid_configurations::show);
    route.get("/.well-known/jwks.json", openid_keys::index);
    route.get("/oauth/authorize", oauth_authorizations::create);
    route
        .post("/oauth/reauthentication", oauth_reauthentications::store)
        .middleware(Authenticate);
    route.get("/oauth/logout", oauth_logouts::show);
    route.post("/oauth/logout", oauth_logouts::store);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}

/// Where developers buy licenses for the Panda Panel package.
fn panda_panel(route: &mut Router) {
    use panda::*;

    route.get("/", licenses::index);
    route.get("/orders/create", orders::create);
    route
        .post("/orders", orders::store)
        .middleware(Throttle::per_minute(10).bucket("panda-order"));
    route.get("/orders/{order}", orders::show);
    route.get("/orders/{order}/contract", order_contracts::show);
    route
        .post("/orders/{order}/payment", order_payments::store)
        .middleware(Throttle::per_minute(10).bucket("panda-payment"));
    route
        .post("/orders/{order}/status", order_status_checks::store)
        .middleware(Throttle::per_minute(10).bucket("panda-status"));

    route.get("/licenses/{panda_license}", licenses::show);
    route
        .post("/licenses/{panda_license}/renewals", license_renewals::store)
        .middleware(Throttle::per_minute(10).bucket("panda-order"));
    route
        .post("/licenses/{panda_license}/upgrade", license_upgrades::store)
        .middleware(Throttle::per_minute(10).bucket("panda-order"));
    route.put("/licenses/{panda_license}/domain", license_domains::update);
    route.post("/licenses/{panda_license}/key", license_keys::store);
    route.post("/licenses/{panda_license}/key-reveal", license_key_reveals::store);
    route.post("/licenses/{panda_license}/refund", license_refunds::store);
    route.put("/licenses/{panda_license}/refund", license_refunds::update);
    route.delete("/licenses/{panda_license}/refund", license_refunds::destroy);
}

/// The support console, for the support team and nobody else.
fn support(route: &mut Router) {
    use superadmin::*;

    route.get("/support-sessions", support_sessions::index);
    route.get("/support-sessions/{support_session}", support_sessions::show);
    route.post("/tenants/{tenant:slug}/support-sessions", support_sessions::store);
    route.post("/tenants/{tenant:slug}/support-operations", support_operations::store);
    route.get("/support-operations/{support_operation}", support_operations::show);
    route.delete("/support-sessions/{support_session}", support_sessions::destroy);
    route.post(
        "/support-sessions/{support_session}/statements",
        support_statements::store,
    );
    route.get("/support-statements/{support_statement}", support_statements::show);
    route.get("/support-changes", support_changes::index);
    route.post("/support-sessions/{support_session}/changes", support_changes::store);
    route.get("/support-changes/{support_change_request}", support_changes::show);
    route.delete("/support-changes/{support_change_request}", support_changes::destroy);
    route.post(
        "/support-changes/{support_change_request}/decision",
        support_change_decisions::store,
    );
    route.get("/support-operation-approvals", support_operation_approvals::index);
    route.get(
        "/support-operation-approvals/{support_operation_approval}",
        support_operation_approvals::show,
    );
    route.post(
        "/tenants/{tenant:slug}/support-operation-approvals",
        support_operation_approvals::store,
    );
    route.delete(
        "/support-operation-approvals/{support_operation_approval}",
        support_operation_approvals::destroy,
    );
    route.post(
        "/support-operation-approvals/{support_operation_approval}/decision",
        support_operation_approval_decisions::store,
    );
    route.post(
        "/support-operation-approvals/{support_operation_approval}/run",
        support_operation_approval_runs::store,
    );
}

/// The platform operator's pages.
fn platform(route: &mut Router) {
    use superadmin::*;

    route.get("/", overview::show);
    route.get("/search", search::index);

    route.get("/users", users::index);
    route.get("/users/{user}", users::show);
    route.delete("/users/{user}", users::destroy);
    route.post("/users/{user}/suspension", user_suspensions::store);
    route.delete("/users/{user}/suspension", user_suspensions::destroy);
    route.post("/users/{user}/securing", user_securings::store);
    route.delete("/users/{user}/two-factor", user_two_factors::destroy);

    route.get("/tenants", tenants::index);
    route.get("/tenants/{tenant:slug}", tenants::show);
    route.post("/tenants/{tenant:slug}/suspension", tenant_suspensions::store);
    route.delete("/tenants/{tenant:slug}/suspension", tenant_suspensions::destroy);
    route.post("/tenants/{tenant:slug}/provisioning", tenant_provisionings::store);

    route.get("/applications", applications::index);
    route.post("/applications", applications::store);
    route.put("/applications/{app}", applications::update);
    route.put("/applications/{app}/price", application_prices::update);
    route.post("/applications/{app}/retirement", application_retirements::store);
    route.delete("/applications/{app}/retirement", application_retirements::destroy);

    route.get("/clients", clients::index);
    route.post("/clients", clients::store);
    route.get("/clients/{oauth_client}", clients::show);
    route.put("/clients/{oauth_client}", clients::update);
    route.post("/clients/{oauth_client}/secret", client_secrets::store);
    route.delete("/clients/{oauth_client}/tokens", client_tokens::destroy);
    route.post("/clients/{oauth_client}/suspension", client_suspensions::store);
    route.delete("/clients/{oauth_client}/suspension", client_suspensions::destroy);
    route.post("/clients/{oauth_client}/test-notice", client_test_notices::store);

    route.get("/panda-licenses", panda_licenses::index);
    route.post("/panda-licenses", panda_licenses::store);
    route.get("/panda-licenses/{panda_license}", panda_licenses::show);
    route.put("/panda-licenses/{panda_license}", panda_licenses::update);
    route.post(
        "/panda-licenses/{panda_license}/extension",
        panda_license_extensions::store,
    );
    route.post("/panda-licenses/{panda_license}/key", panda_license_keys::store);
    route.post(
        "/panda-licenses/{panda_license}/revocation",
        panda_license_revocations::store,
    );
    route.delete(
        "/panda-licenses/{panda_license}/revocation",
        panda_license_revocations::destroy,
    );
    route.post(
        "/panda-licenses/{panda_license}/refund/processing",
        panda_refund_processings::store,
    );
    route.delete(
        "/panda-licenses/{panda_license}/refund/processing",
        panda_refund_processings::destroy,
    );
    route.post(
        "/panda-licenses/{panda_license}/refund/completion",
        panda_refund_completions::store,
    );
    route.post(
        "/panda-licenses/{panda_license}/refund/rejection",
        panda_refund_rejections::store,
    );
    route.post("/panda-orders/{order}/review", panda_order_reviews::store);

    route.get("/billing", billing::index);
    route.get("/package", package::show);
    route.get("/security", security::show);
    route.post("/security/signing-keys", signing_keys::store);
    route.get("/audit", audit_events::index);
}

/// The pages of one tenant. Nested records must belong to the tenant in the URL.
fn console(route: &mut Router) {
    route.get("/", tenants::show);
    route
        .post("/provisioning", tenant_provisionings::store)
        .middleware(Throttle::per_minute(6).bucket("provisioning"));

    route.get("/apps", tenant_applications::index);
    route.get("/apps/{app}/install-plan", install_plans::show);
    route.post("/apps/{app}", tenant_applications::store);
    route.delete("/apps/{app}", tenant_applications::destroy);
    route.put("/apps/{app}/access-management", app_access_managements::update);

    route.get("/companies", companies::index);
    route.post("/companies", companies::store);
    route.put("/companies/{company}", companies::update);
    route.post("/companies/{company}/archive", company_archives::store);
    route.delete("/companies/{company}/archive", company_archives::destroy);
    route.post("/companies/{company}/branches", branches::store);

    route.get("/members", members::index);
    route
        .post("/members", members::store)
        .middleware(Throttle::per_minute(20).bucket("invite"));
    route.put("/members/{membership}", members::update);
    route.delete("/members/{membership}", members::destroy);
    route.post("/members/{membership}/suspension", member_suspensions::store);
    route.delete("/members/{membership}/suspension", member_suspensions::destroy);
    route.put("/members/{membership}/apps/{app}", member_applications::update);

    route.get("/audit", audit_events::index);

    route.get("/billing", billing::index);
    route.post("/billing/invoices", invoices::store);
    route.get("/billing/invoices/{invoice}", invoices::show);
    route
        .post("/billing/invoices/{invoice}/payment", invoice_payments::store)
        .middleware(Throttle::per_minute(10).bucket("invoice-payment"));
    route
        .post("/billing/invoices/{invoice}/status", invoice_status_checks::store)
        .middleware(Throttle::per_minute(10).bucket("invoice-status"));
}
