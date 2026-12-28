# SDD ledger — plan: docs/superpowers/plans/2026-12-17-sso-sas-nuxt.md
Ruling: no git here — no commits, no sdd scripts; the ledger lines are written by hand, BASE is the package directory being new — cost: no per-task diff, the final review reads the files.
Ruling: work in place (no worktree possible without git) — the package folder is new; only Package.tsx is pre-existing (copy in orig/) — cost: none beyond the above.
Pre-flight: T1→T2..T7 types/config; T2→T4,T5,T7 SsoStore; T3→T4..T8 FakePlatform (T8 adds approve + authorize/logout routes); T4→T5,T6,T7 Sso interface; T7→T8 SessionResponse. No conflicts found.
Task 1: complete (tests: vitest config+origin → 26/26, tsc ok)
Task 2: complete (tests: vitest store → 11/11, redis db15 empty, tsc ok)
Task 3: complete (tests: vitest fake-platform → 9/9, tsc ok)
Task 4: Ruling: completeSignIn takes an optional previousSessionId and drops that grant — spec requires a new session id per sign-in; without this the replaced session stays usable to whoever holds the old cookie — cost if wrong: one unused parameter.
Task 4: Ruling: token endpoint 429 is treated as 503 (session kept), where sso-sas ends the session — a rate limit is not a refusal — cost if wrong: a person retries instead of signing in again.
Task 4: complete (tests: vitest sign-in → 15/15, tsc ok)
Task 5: complete (tests: vitest checks+access-token+two-instances → 24/24, redis db15 empty, sign-out-lock mutation caught, tsc ok)
Task 6: Ruling: the sign-in's synced marker is taken before asking userinfo (sso-sas takes it after) — a change announced between the answer and the write would otherwise be missed — cost if wrong: one extra userinfo call.
Task 6: complete (tests: vitest notices → 14/14, ordering mutation caught, tsc ok)
Task 7: complete (tests: vitest e2e/server → 12/12, playground build ok, start without settings exits naming SSO_SAS_URL, nuxt typecheck ok)
Task 8: complete (tests: vitest fake-platform+e2e pages+server → 29/29, tsc + nuxt typecheck ok)
Task 9: Ruling: useSso has a written-out UseSso return type and test/package.test.ts guards the built .d.ts — the published types were any — cost if wrong: none.
Task 9: complete (tarball + path install build and typecheck in an app outside the repo, sign-in ok on: memory, redis, sub-path /portal, nuxt dev; test/package 1/1; scratch app NOT removed: removal refused by the safety check, left for the user)
Task 10: complete (vp check 3 files clean, types:check ok, build ok, cargo test superadmin_package 2/2; browser look pending, done with Task 11)
Task 11: complete (no git; real platform on temp db: sign-in+tenant PASS; access change <=60s PASS; suspend hook + session ended PASS; sign-out ends app and platform PASS; panel Rust/Nuxt tabs desktop+mobile PASS; temp db/roles dropped; tests: npx vitest run -> 120/120, tsc + playground typecheck OK, redis db15 empty)
Task 11: Ruling: the inner guide tabs spilled out of their box at 390px, on the old Rust tab as well (my Nuxt tab copied the classes) - fixed both with one class change, measured RED->GREEN in the browser - costs: one unasked line changed in Package.tsx
Final review: fresh reviewer (fable), with fixes. One fix pass:
Final: fixed two windows starting sign-in at once (one got invalid_state) — e2e "lets two windows that start sign-in..." RED->GREEN, suite 129/129
Final: fixed any 4xx from a proxy or a wrong client secret ending sessions — checks "keeps the session when..." x5 + "...client secret" RED->GREEN, suite 129/129
Final: fixed (re-graded from minor) non-ASCII returnTo answered 500 — sign-in test RED->GREEN
Final: fixed (re-graded) Redis error detail sent to the browser and never logged — store test RED->GREEN
Final: fixed (re-graded) re-sync accepted a missing userId (an ORM may read undefined as "no filter") — notices test RED->GREEN
Final: fixed (re-graded) panel testing example failed when pasted — snippet run RED->GREEN; README + panel now say a sub-path app sets app.baseURL
Final: Ruling: only 400 invalid_grant (token) and 401/403 invalid_token (userinfo) end a session; every other answer is 503 (sso-sas ends the session on any 4xx) — nobody is let in either way — cost if wrong: a refusal in a new shape shows 503 instead of a sign-in.
Final: Ruling: each pending sign-in has its own cookie, limited to the callback path — cost if wrong: repeated abandoned sign-ins leave up to 10 minutes of cookies on the callback.
Final: Ruling: a late logout notice can end a newer sign-in (same as sso-sas; fixing needs the platform, out of scope) — cost: the person signs in again.
Final: Ruling: suspend/restore can arrive out of order (known limitation in the spec) — cost: an app keeps an account suspended until the next change.
Final: Ruling: no ID token / nonce check; identity comes from userinfo over the server's own channel, as the spec says — cost if wrong: less defence in depth than a full OIDC client.
Final: Ruling: idle timeout only, no absolute lifetime (spec) — cost: a session in use lasts as long as the platform keeps approving it.
Final: Ruling: tokens are not revoked at the platform when sync throws or on sign-out (as sso-sas; they never leave the server) — cost: they stay valid until they expire.
Final: Ruling: no rate or body-size limits in the module (application/proxy's job) — cost: a flood of /redirect fills the memory store for 10 minutes.
Final: Ruling: SSO_SAS_APP_URL may be plain http (spec requires https for the platform only) — cost: a misconfigured production app sends the cookie without Secure.
Final: Ruling: playground /api/token returns an access token (test fixture, not in the docs) — cost: someone copies it.
Final: minor (deferred): returnTo with /.. can leave the sub-path (same origin)
Final: minor (deferred): route middleware does not return navigateTo, so a protected page may mount briefly as guest
Final: minor (deferred): replaced session dropped outside the lock; dead cookie cleared by name (tens of ms window)
Final: minor (deferred): store failure right after a refresh loses the new refresh token, and the next use revokes the person's tokens (as sso-sas)
Final: minor (deferred): public types (Identity, Tenant, SsoContext) and the core are not exported; npm run typecheck skips the adapter
Final: minor (deferred): docs still silent on login(returnTo) without base, getSso throwing 503, production not reading .env; README and panel use different example paths
Final: minor (deferred): no __Host- cookie prefix; session ids stored raw; useSso().error passes any ?sso_error text; no accept header on platform calls
Final: minor (deferred): no e2e under a sub-path or with Redis down; secret-change test covers only the 61 s branch
Follow-up (asked by the user): Identity and Tenant exported from 'sso-sas-nuxt' — test/package RED->GREEN; middleware returns navigateTo so a guest never sees the protected page — e2e pages RED->GREEN. package+pages+server 23/23, tsc + playground typecheck ok. Both leave the deferred list; SsoContext, SsoAccount and the core are still not exported.
Follow-up (asked by the user): SsoContext and SsoAccount exported too — test/package RED->GREEN 2/2, tsc + playground typecheck ok. Still not exported: the core.
Follow-up (asked by the user): all remaining deferred minors done — package 150/150, tsc + playground typecheck ok (now part of npm run typecheck), cargo superadmin_package 2/2, redis db15 empty.
Ruling: on https both cookies get __Host- (login cookie then needs Path=/, capped at 10 pending) — cost if wrong: an existing https session signs in once more; more than 10 half-finished sign-ins clear the earlier ones.
Ruling: the store holds sha256 of session ids — cost: sessions made by the earlier build are not found (nothing was released).
Ruling: a returnTo that leaves the sub-path goes to SSO_SAS_HOME — cost: none known.
Ruling: sso-sas-nuxt/core is exported (spec: core ready for other frameworks) — cost if unwanted: one public entry to keep stable.
