# SSO gaps, OIDC, account lifecycle, passkeys

Asked for by the user on 2026-12-09, after the 100-question SSO review. Four parts, in order, test first. Source snapshot before starting: `scratchpad/before-four/source.tar` (no git in this project).

## 1. Gaps
- [x] Registration never says an email is taken: no auto-login, same answer both ways, the owner gets a "you already have an account" email. Same for `/auth/complete`.
- [x] `tenants:backup` (no slug) also backs up the central database.
- [x] `MFA_REQUIRED_FOR_ADMINS` also gates `/oauth/authorize` and token issue.
- [x] Email notice on password change and reset.
- [x] Login limits counted before the password check; per-account limit (30/hour, cleared by password reset); per-IP burst guard.
- [x] `TRUSTED_PROXIES` config.

## 2. OIDC
- [x] Discovery, JWKS, RS256 ID token (`rsa` crate generates keys, `ring` signs), key rotation command.
- [x] `scope`, `nonce`, `prompt`, `max_age`, `auth_time`, `iss` on the callback; `state` now required.
- [x] `aud` in userinfo, userinfo by POST, `id_token_hint` and `state` on logout.

## 3. Account lifecycle and notices to apps
- [x] Back-channel logout and signed account events (updated, suspended, restored, deleted), delivered by a retried job.
- [x] Change email: password, link to the new address, notice to the old one, never says an email is taken.
- [x] Delete account: password; refused for the only owner of a tenant with other members; a tenant with nobody else is suspended, not dropped. `users:delete` for the operator.

## 4. Passkeys
- [x] WebAuthn with ES256 and RS256, user verification required, no attestation. Sign in without a code.
- [x] Password sign-in and the admin MFA requirement stay TOTP.
- [x] Account page and login page UI; browser check with Chrome's virtual authenticator.

## Finish
- [x] `cargo test`, `cargo clippy --all-targets`, `cargo fmt`, `npm run types:check`, `npm run check`, `npm run build:ssr`, docs, dev database migrated.
