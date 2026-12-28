# SDD ledger — plan: docs/superpowers/plans/2026-12-17-ai-tools-billing-stage-1.md
Baseline snapshot: orig/ (no git in this folder)
Ruling: no git init for SSO-AUTH (asked, not approved) — snapshot used for diff and rollback — costs nothing if wrong
Task 1: complete — in_app_billing 2/2, billing 14/14, console_sso 6/6
Task 2: complete — in_app_billing 7/7, oauth 19, oidc 12, access_notices 9, app_notices 6, app_access_api 30, billing 14
Ruling: userinfo sends two_factor only to clients tied to a catalogue application (oidc test: an unlinked client learns only what it asked for) — cost if wrong: an app without --app cannot see 2FA status
Task 3: complete — in_app_billing 14/14, billing 14/14
Ruling: a subscription paid before anchored_at existed counts windows from created_at; an unpaid grace (ends_at <= created_at) has no quota — cost if wrong: legacy window days shift (local data only)
Task 4: complete — in_app_billing 17/17
Task 5: complete — in_app_billing 22/22
Task 6: complete — in_app_billing 26/26, billing 14/14
Task 7: complete — in_app_billing 30/30, superadmin_access 7, superadmin_applications 8, superadmin_overview 5, console_sso 6; types:check, vp check (4 files), build clean
Task 8: complete — docs; clippy + fmt --check clean; 11 test files 147/147; test databases clean
Ruling: a billing page is refused for an application with prerequisites (plan conflict: renewal_invoice bills prerequisites too, but the billing API only lists and pays invoices of this app alone, so such an invoice would be unpayable from the app) — cost if wrong: such an app cannot have a billing page until the rule for shared invoices is decided
Ruling: the quota field sits on the superadmin Applications page, where the price is set, not on the Billing page the spec names (plan's choice) — cost if wrong: the operator looks in the wrong place
Final review: fresh reviewer (fable) — no Critical, 2 Important, 7 Minor; verdict "with fixes"
Final: fixed long return_url burning the invoice's only payment page — a_return_address_too_long_to_keep_is_refused_before_a_page_is_opened RED→GREEN
Final: fixed access-changed notice listing a lapsed owner as fully in — a_lapsed_owners_access_notice_carries_the_billing_pass_only RED→GREEN
Final: fixed (re-graded Important: pays and gets no quota) period bought without a quota — time_paid_for_before_the_quota_existed_gets_the_prices_quota RED→GREEN
Final: fixed (re-graded Important: hole in my ruling) prerequisites added after the flag — a_prerequisite_cannot_be_given_to_an_application_with_a_billing_page RED→GREEN
Final: fixed (re-graded Important: orphan client, secret lost) sso:client --billing-page refused late — the_console_registers_nothing_when_a_billing_page_is_refused RED→GREEN
Final: suite after fix pass 152/152 (11 targeted files; full suite not run, per user rule); clippy + fmt clean; test databases clean
Final: minor (deferred): price removed then set again gives a long-lapsed tenant a grace with a full quota window
Final: minor (deferred): a running subscription from before anchored_at is re-anchored at its first renewal (local data only)
Final: minor (deferred): return_url is forwarded to Midtrans as sent, not normalised
Final: minor (deferred): one 60/min write bucket per client covers list, create, pay and status for all tenants
Final: minor (deferred): invoices_of loads every invoice of the tenant before keeping 24
Final: minor (deferred): the actor check matches any permission ending .billing, not the exact name
Final: Ruling: no notice at lapse or on payment — apps already must call userinfo every 60 s — cost if wrong: up to 60 s of stale access
Final: Ruling: refunds and chargebacks do not withdraw time or quota — known gap in the spec, documented — cost if wrong: a refunded tenant keeps what was bought
Final: Ruling: how the package and AI-TOOLS treat quota null, app_role and the 60 s poll — carried into stage 2 to 4 plans — cost if wrong: none yet
Final: Ruling: two payment pages opened at once, second is refused; old pending invoice payable 24 h at old price; grace days free when paid in grace; Midtrans order_id not compared; launcher still lists the app when lapsed — all unchanged behaviour of the console — cost if wrong: same as today
Final: Ruling: quota windows turn over at the payment's time of day, not at a Jakarta day boundary — spec silent — cost if wrong: a reset at an odd hour
Final: Ruling: AITOOLS is not seeded and subscription_periods is never pruned — documented operator step; table grows one row per payment — cost if wrong: one manual step
Final: Ruling: workspace kept, not deleted — no git here, orig/ is the only way back — cost if wrong: a stray ignored folder
