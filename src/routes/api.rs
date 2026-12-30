use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::{
    app_access, app_access_revocations, app_billing, app_invoice_payments, app_invoice_status_checks, app_invoices,
    apple_callbacks, midtrans_notifications, oauth_tokens, oauth_userinfo, panda_license_checks,
};

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route
        .post("/oauth/token", oauth_tokens::store)
        // Server-side applications exchange every user's tokens from one address...
        .middleware(Throttle::per_minute(600).bucket("oauth-token"));
    route
        .post("/oauth/revoke", oauth_tokens::destroy)
        .middleware(Throttle::per_minute(60).bucket("oauth-revoke"));
    // Limited per client in the handler, once the client has proved itself.
    route.post("/tenants/{tenant}/app-access", app_access::store);
    route.post(
        "/tenants/{tenant}/app-access/revocations",
        app_access_revocations::store,
    );
    // An application's own billing pages; limited per client in the handlers.
    route.get("/tenants/{tenant}/subscription", app_billing::show);
    route.post("/tenants/{tenant}/invoices/list", app_invoices::index);
    route.post("/tenants/{tenant}/invoices", app_invoices::store);
    route.post(
        "/tenants/{tenant}/invoices/{invoice}/payment",
        app_invoice_payments::store,
    );
    route.post(
        "/tenants/{tenant}/invoices/{invoice}/status",
        app_invoice_status_checks::store,
    );
    route.get("/oauth/userinfo", oauth_userinfo::show);
    route.post("/oauth/userinfo", oauth_userinfo::show);
    // Limited per key in the handler as well.
    route
        .post("/panda-panel/license-checks", panda_license_checks::store)
        .middleware(Throttle::per_minute(120).bucket("panda-license-check"));
    route
        .post("/payments/midtrans/notification", midtrans_notifications::store)
        .middleware(Throttle::per_minute(300).bucket("midtrans-notification"));
    route
        .post("/auth/apple/callback", apple_callbacks::store)
        .middleware(Throttle::per_minute(60).bucket("apple-callback"));

    route.fallback(async || laravel::abort(404));
}
