# SDD ledger — plan: docs/superpowers/plans/2026-12-17-sso-sas-nuxt-billing.md
Baseline snapshot: orig/ (no git in this folder)
Pre-flight: T1 types -> T2-T4 consume, no conflict; T2 SsoBilling/billingClient/answer table -> T3 extends it, no conflict; T3 methods -> T4 SsoRequestBilling mirrors them with sessionId from the cookie, no conflict; T4 playground route /api/billing/[tenant] -> T5 calls it, no conflict
Task 1: complete — sign-in, checks, fake-platform, notices 73/73; tsc clean
Task 2: complete — billing + fake-platform 25/25; tsc clean
Task 3: complete — billing + fake-platform 40/40; tsc clean
Task 4: complete — e2e billing + server 20/20; npm run typecheck clean
Task 5: complete — e2e bun 1/1 (seen failing with a wrong secret); folder install with bun 1.4.4 + nuxt 4.7.1 builds for bun and answers 302 to the platform
Task 6: complete — 12 test files 156/156; typecheck and build clean; redis db 15 empty before and after; version 0.2.0
Note: the scratchpad consumer folder of the Task 5 install check is left in place (its removal was refused by a safety check)
Note for stage 3: bun copies the folder at install time (reinstall after package changes); use a relative file: path
Final review: fresh reviewer (fable) — no Critical, 2 Important, 6 Minor; verdict "with fixes"
Final: fixed anyone signed in could spend the platform's shared billing limit — e2e billing "tells the page why someone may not pay, without asking the platform" and "hides an organisation" RED→GREEN
Final: fixed FakePlatform lapsed/grace unlike the platform (quota, dates, permissions) — billing "the fake stands in for a late payer as the platform does" (4) RED→GREEN
Final: suite after fix pass 161/161 (12 files; redis-only files untouched); typecheck and build clean; redis db 15 empty
Ruling: useSsoBilling also checks membership and the .billing permission from the session before asking (beyond the plan) — keeps others off the shared limit; the platform still decides — cost if wrong: someone just promoted waits up to 60 s
Ruling: FakePlatform names invoice lines after the permission (demo.billing -> DEMO) — test-only — cost if wrong: none outside tests
Ruling: the playground page lists invoices only for those who may pay, mirroring the README — cost if wrong: none outside tests
Final: minor (deferred): FakePlatform differs in smaller ways (settle resets a custom price and quota and widens the window; a second pay replaces the return address; a fragment or over-long return_url is accepted; it cannot answer 429)
Final: minor (deferred): billing answers 401 invalid_actor for up to a minute when the platform drops an access token early
Final: minor (deferred): 429 loses Retry-After and a 502 from the payment provider reads as the platform being unreachable
Final: minor (deferred): createInvoice or pay called from a GET handler is not origin-checked
Final: minor (deferred): pay with a non-text returnTo gives 500; ".." in it can leave the application's sub-path (same origin)
Final: minor (deferred): twoFactor is account-wide, so a session opened before it was switched on reads true; README says "cukup periksa" — weigh in stage 3 for operator and finance actions
Final: Ruling: the platform's 60/min limit per client, taken before the actor check, stands (stage 1) — the package now keeps non-payers off it — cost if wrong: a busy application sees 429
Final: Ruling: two_factor stays account-level, as the spec says — cost if wrong: see the deferred minor
Final: Ruling: h3's "Server Error" statusMessage on 4xx is older behaviour — cost if wrong: a misleading status text
Final: Ruling: what Midtrans appends to the return address is unknown here; AI-TOOLS ignores the query and calls check — cost if wrong: none if it does
Final: Ruling: caching until grace_ends_at, refunds and npm publication are stages 3-4 or out of scope — cost if wrong: none yet
Final: Ruling: workspace kept (no git); scratch leftovers under the session scratchpad and vite caches in node_modules left alone — cost if wrong: disk space
