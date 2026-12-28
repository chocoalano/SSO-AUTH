# Access notices and incident tools

Asked for by the user on 2026-12-09 (items 1 and 2 of the SSO re-review: questions 10, 15, 19, 94, 97). Test first. Source snapshot before starting: `scratchpad/before-access/source.tar` (no git in this project).

## 1. Notices when access changes
- [x] `urn:esas:event:access-changed` carries what the person may open now (`tenants: [{id, role, app_role}]`), worked out at delivery so a late or reordered delivery can't mislead.
- [x] Sent on: member removed, suspended, restored, role or app access changed, application deactivated, tenant suspended by the operator. Only to applications that deal with the change and that the person has signed in to.
- [x] When nothing grants access any more: tokens revoked and back-channel logout sent, so a standard OIDC library reacts too.
- [x] Hourly `sso:close-access` catches what has no moment of its own (a subscription running out).
- [x] Guide: access notices, JWKS caching, clock tolerance; example client checks the ID token and receives both notices.

## 2. Incident tools
- [x] `sso:rotate-secret`: new secret, old one works for 24 hours; `--revoke-old` for a leak stops it at once and revokes the application's tokens.
- [x] `sso:clients`: what is registered and how old each secret is.
- [x] `users:secure`: removes every way in that a thief could have added (password, passkeys, social sign-in, authenticator, pending email change), optionally restores the address.
- [x] `docs/sso-incidents.md`, using only commands that exist.

## Finish
- [x] `cargo test`, `cargo clippy --all-targets`, `cargo fmt`, `npm run types:check`, `npm run check`, `npm run build:ssr`, end-to-end run with the example client, dev database migrated.
