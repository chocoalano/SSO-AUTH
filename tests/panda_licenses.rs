use app::actions::panda_licenses::{self, Details};
use app::actions::{oauth, oidc, panda_signing};
use app::models::{Edition, KeyRole, PandaLicense, PandaSigningKey, Standing};
use app::support::jws;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::db::{self, col};
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Dates, ToSpan};
use ring::signature::RSA_PKCS1_2048_8192_SHA256;
use serde_json::{Value, json};

#[laravel::test]
async fn the_first_keys_are_an_active_one_and_a_standby(_app: Application) -> laravel::Result<()> {
    let keys = panda_signing::keys().await?;

    let roles: Vec<Option<KeyRole>> = keys.iter().map(|key| key.role).collect();
    assert_eq!(roles, [Some(KeyRole::Active), Some(KeyRole::Standby)]);
    assert_ne!(keys[0].kid, keys[1].kid);

    let again: Vec<String> = panda_signing::keys().await?.into_iter().map(|key| key.kid).collect();
    assert_eq!(again, [keys[0].kid.clone(), keys[1].kid.clone()]);

    Ok(())
}

#[laravel::test]
async fn asking_for_the_first_keys_at_once_makes_one_pair(_app: Application) -> laravel::Result<()> {
    let (one, two, three) = tokio::join!(panda_signing::keys(), panda_signing::keys(), panda_signing::keys());

    let kids = |keys: Vec<PandaSigningKey>| -> Vec<String> { keys.into_iter().map(|key| key.kid).collect() };
    let first = kids(one?);
    assert_eq!(first.len(), 2);
    assert_eq!(kids(two?), first);
    assert_eq!(kids(three?), first);
    assert_eq!(PandaSigningKey::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn rotating_promotes_the_standby_the_package_already_trusts(_app: Application) -> laravel::Result<()> {
    let before = panda_signing::keys().await?;

    let active = panda_signing::rotate().await?;

    assert_eq!(active.kid, before[1].kid);
    let after = panda_signing::keys().await?;
    assert_eq!(after[0].kid, before[1].kid);
    assert_eq!(after[1].role, Some(KeyRole::Standby));
    assert!(before.iter().all(|old| old.kid != after[1].kid));
    let replaced = PandaSigningKey::find_or_fail(before[0].id).await?;
    assert_eq!(replaced.role, None);

    Ok(())
}

#[laravel::test]
async fn the_key_is_only_rotated_when_told_the_package_is_ready(app: Application) -> laravel::Result<()> {
    let before = panda_signing::keys().await?;
    let question = "Apakah semua versi package yang masih dipakai pembeli sudah memuat kunci cadangan itu?";

    app.command("panda:rotate-key").await.assert_failed();
    app.command("panda:rotate-key")
        .expects_confirmation(question, false)
        .await
        .assert_failed();
    assert_eq!(panda_signing::keys().await?[0].kid, before[0].kid);

    app.command("panda:rotate-key")
        .expects_confirmation(question, true)
        .await
        .assert_successful();
    assert_eq!(panda_signing::keys().await?[0].kid, before[1].kid);

    Ok(())
}

#[laravel::test]
async fn the_public_keys_are_printed_for_the_package(app: Application) -> laravel::Result<()> {
    let keys = panda_signing::keys().await?;

    let printed = app.command("panda:public-keys").await;

    printed.assert_successful();
    for key in &keys {
        printed.assert_output_contains(&key.kid);
    }
    printed.assert_output_contains("BEGIN PUBLIC KEY");
    printed.assert_output_missing("PRIVATE");

    Ok(())
}

fn details(domain: Option<&str>) -> Details {
    Details {
        edition: Edition::Single,
        name: "Toko Maju".to_owned(),
        email: "budi@toko.id".to_owned(),
        domain: domain.map(str::to_owned),
    }
}

async fn licensed(domain: &str) -> laravel::Result<(PandaLicense, String)> {
    panda_licenses::issue(details(Some(domain)), 1).await
}

#[test]
fn a_domain_is_kept_as_its_bare_name() {
    for (typed, kept) in [
        ("toko.id", "toko.id"),
        ("https://WWW.Toko.id:8443/admin?x=1", "toko.id"),
        (" Admin.Toko.id. ", "admin.toko.id"),
        ("http://toko-maju.co.id", "toko-maju.co.id"),
        ("toko.vercel.app", "toko.vercel.app"),
    ] {
        assert_eq!(panda_licenses::domain_of(typed).as_deref(), Some(kept), "{typed}");
    }

    for refused in [
        "",
        "toko",
        "localhost",
        "127.0.0.1",
        "http://[::1]/",
        "toko.test",
        "toko.local",
        "*.toko.id",
        "budi@toko.id",
        "toko maju.id",
        "www.id",
        "htps://toko.id",
        "foo://127.0.0.1",
        // Shared by many owners, so a license for one would cover them all.
        "co.id",
        "www.my.id",
        "vercel.app",
        "github.io",
    ] {
        assert_eq!(panda_licenses::domain_of(refused), None, "{refused}");
    }
}

#[laravel::test]
async fn a_license_covers_its_domain_and_what_is_under_it(_app: Application) -> laravel::Result<()> {
    let (license, _) = licensed("toko.id").await?;
    for host in ["toko.id", "www.toko.id", "a.b.toko.id"] {
        assert!(license.covers(host), "{host}");
    }
    for host in ["palsutoko.id", "toko.id.jahat.com", "id", ""] {
        assert!(!license.covers(host), "{host}");
    }

    let (narrow, _) = licensed("admin.toko.id").await?;
    assert!(!narrow.covers("toko.id"));

    let (open, _) = panda_licenses::issue(details(None), 1).await?;
    assert!(!open.covers("toko.id"));

    Ok(())
}

#[laravel::test]
async fn extending_adds_to_what_is_left_or_starts_today(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let (license, _) = licensed("toko.id").await?;
    let start = laravel::now().timestamp();
    assert_eq!(license.ends_at, start.plus(1_i64.months()));

    // The same stale copy twice: neither extension may be lost.
    panda_licenses::extend(license.clone(), 3).await?;
    let extended = panda_licenses::extend(license.clone(), 1).await?;
    assert_eq!(
        extended.ends_at,
        start.plus(1_i64.months()).plus(3_i64.months()).plus(1_i64.months())
    );

    app.travel(400.days());
    assert_eq!(
        PandaLicense::find_or_fail(license.id).await?.standing(),
        Standing::Expired
    );
    let renewed = panda_licenses::extend(license, 1).await?;
    assert_eq!(renewed.ends_at, laravel::now().timestamp().plus(1_i64.months()));
    assert_eq!(renewed.standing(), Standing::Active);

    Ok(())
}

#[laravel::test]
async fn the_key_is_stored_encrypted(_app: Application) -> laravel::Result<()> {
    let (license, key) = licensed("toko.id").await?;

    assert!(key.starts_with("panda_") && key.len() == 46);
    assert!(key.ends_with(&license.key_hint));
    let stored: String = db::table("panda_licenses")
        .filter(col("id").eq(license.id))
        .value("key")
        .await?
        .expect("a key");
    assert!(!stored.contains(&key));
    assert_eq!(*PandaLicense::find_or_fail(license.id).await?.key, key);

    Ok(())
}

async fn ask(app: &Application, body: Value) -> TestResponse {
    app.post("/api/panda-panel/license-checks").json(body).await
}

/// The claims of the answer, checked the way the package will: with a public key it already has.
async fn answer(app: &Application, key: &str, domain: &str) -> laravel::Result<Value> {
    let response = ask(app, json!({ "key": key, "domain": domain, "version": "1.0.0" })).await;
    response.assert_ok().assert_header("cache-control", "no-store");
    let body: Value = response.json();
    let token = body["token"].as_str().expect("a token");
    let (message, signature) = token.rsplit_once('.').expect("a signature");
    let (header, claims) = message.split_once('.').expect("a header");
    let decoded = |part: &str| -> Value {
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).expect("base64url")).expect("JSON")
    };

    let active = &panda_signing::keys().await?[0];
    assert_eq!(decoded(header)["kid"], active.kid);
    assert_eq!(decoded(header)["typ"], "panda-license+jwt");
    jws::public_parts(&active.private_key)?
        .verify(
            &RSA_PKCS1_2048_8192_SHA256,
            message.as_bytes(),
            &URL_SAFE_NO_PAD.decode(signature).expect("base64url"),
        )
        .expect("the signature matches");

    Ok(decoded(claims))
}

const DAY: i64 = 24 * 60 * 60;

#[laravel::test]
async fn an_active_key_is_answered_with_a_signed_permit(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let (license, key) = licensed("toko.id").await?;
    let now = laravel::now().timestamp().as_second();

    let claims = answer(&app, &key, "Admin.Toko.id").await?;

    assert_eq!(
        claims,
        json!({
            "iss": oidc::issuer(),
            "sub": oauth::fingerprint(&key),
            "status": "active",
            "edition": "single",
            "domain": "toko.id",
            "iat": now,
            "exp": now + 14 * DAY,
            "refresh_after": now + DAY,
            "ends_at": license.ends_at.as_second(),
        })
    );

    Ok(())
}

#[laravel::test]
async fn a_license_moves_to_the_other_edition_with_the_same_key(app: Application) -> laravel::Result<()> {
    let (license, key) = licensed("toko.id").await?;

    let moved = Details {
        edition: Edition::Saas,
        ..details(Some("toko.id"))
    };
    panda_licenses::change(license, moved).await?;

    let claims = answer(&app, &key, "toko.id").await?;
    assert_eq!(
        (&claims["status"], &claims["edition"]),
        (&json!("active"), &json!("saas"))
    );

    Ok(())
}

#[laravel::test]
async fn a_permit_never_outlives_the_subscription(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let (license, key) = licensed("toko.id").await?;
    let ends_at = license.ends_at.as_second();

    app.travel_to(license.ends_at.minus(3_i64.days()));
    assert_eq!(answer(&app, &key, "toko.id").await?["exp"], ends_at);

    app.travel_to(license.ends_at.minus(2_i64.hours()));
    let claims = answer(&app, &key, "toko.id").await?;
    assert_eq!(
        (&claims["exp"], &claims["refresh_after"]),
        (&json!(ends_at), &json!(ends_at))
    );

    Ok(())
}

#[laravel::test]
async fn each_refusal_is_signed_too(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let now = laravel::now().timestamp().as_second();
    let (_, elsewhere) = licensed("toko.id").await?;
    let (_, homeless) = panda_licenses::issue(details(None), 1).await?;
    let (revoked, revoked_key) = licensed("cabut.id").await?;
    panda_licenses::revoke(revoked).await?;
    let (mut ended, ended_key) = licensed("habis.id").await?;
    update!(ended {
        ends_at: laravel::now()
    })
    .await?;
    // More than one thing wrong: the buyer is told the one that has to be solved first.
    let (mut both, both_key) = panda_licenses::issue(details(None), 1).await?;
    update!(both {
        ends_at: laravel::now()
    })
    .await?;
    let (mut all, all_key) = panda_licenses::issue(details(None), 1).await?;
    update!(all {
        ends_at: laravel::now(),
        revoked_at: laravel::now(),
    })
    .await?;

    for (key, domain, status) in [
        ("panda_salah", "toko.id", "unknown"),
        (elsewhere.as_str(), "lain.id", "domain_mismatch"),
        (elsewhere.as_str(), "127.0.0.1", "domain_mismatch"),
        (homeless.as_str(), "toko.id", "domain_missing"),
        (revoked_key.as_str(), "cabut.id", "revoked"),
        (ended_key.as_str(), "habis.id", "expired"),
        (both_key.as_str(), "habis.id", "expired"),
        (all_key.as_str(), "habis.id", "revoked"),
    ] {
        let claims = answer(&app, key, domain).await?;

        assert_eq!(claims["status"], status);
        assert_eq!(claims["domain"], domain);
        assert_eq!(claims["sub"], oauth::fingerprint(key));
        assert_eq!(claims["exp"], now + DAY);
        assert_eq!(claims["refresh_after"], now + 5 * 60);
        assert_eq!(claims["ends_at"].is_null(), status == "unknown");
        assert!(claims["edition"].is_null());
    }

    Ok(())
}

#[laravel::test]
async fn a_wrong_domain_does_not_learn_the_right_one(app: Application) -> laravel::Result<()> {
    let (_, key) = licensed("rahasia-toko.id").await?;

    let claims = answer(&app, &key, "lain.id").await?;

    assert!(!claims.to_string().contains("rahasia-toko"));

    Ok(())
}

#[laravel::test]
async fn a_mistyped_key_is_unknown_and_a_missing_one_is_not_judged(app: Application) -> laravel::Result<()> {
    assert_eq!(answer(&app, "bukan key!", "toko.id").await?["status"], "unknown");

    for incomplete in [
        json!({ "domain": "toko.id" }),
        json!({ "key": "", "domain": "toko.id" }),
        json!({ "key": "panda_x" }),
    ] {
        let response = ask(&app, incomplete).await;
        response.assert_unprocessable();
        assert!(response.json()["token"].is_null());
    }

    Ok(())
}

#[laravel::test]
async fn a_key_pasted_with_spaces_still_counts(app: Application) -> laravel::Result<()> {
    let (_, key) = licensed("toko.id").await?;

    let claims = answer(&app, &format!(" {key}\n"), "toko.id").await?;

    assert_eq!(claims["status"], "active");
    assert_eq!(claims["sub"], oauth::fingerprint(&key));

    Ok(())
}

#[laravel::test]
async fn a_site_is_recognised_however_the_package_writes_it(app: Application) -> laravel::Result<()> {
    let (_, key) = licensed("toko.id").await?;
    for host in ["TOKO.id.", "toko.id:8443", "https://www.toko.id/admin"] {
        assert_eq!(answer(&app, &key, host).await?["status"], "active", "{host}");
    }

    let (_, accented) = licensed(&panda_licenses::domain_of("tokö.id").expect("a domain")).await?;
    assert_eq!(answer(&app, &accented, "tokö.id").await?["status"], "active");

    Ok(())
}

#[laravel::test]
async fn a_warning_about_another_domain_ends_with_what_solves_it(app: Application) -> laravel::Result<()> {
    let (leaked, key) = licensed("toko.id").await?;
    answer(&app, &key, "lain.id").await?;
    panda_licenses::replace_key(PandaLicense::find_or_fail(leaked.id).await?).await?;
    let leaked = PandaLicense::find_or_fail(leaked.id).await?;
    assert_eq!((leaked.mismatched_at, leaked.mismatched_host), (None, None));

    let (moved, key) = licensed("lama.id").await?;
    answer(&app, &key, "admin.baru.id").await?;
    let noticed = PandaLicense::find_or_fail(moved.id).await?;
    let noticed = panda_licenses::change(noticed, details(Some("bukan-itu.id"))).await?;
    assert_eq!(noticed.mismatched_host.as_deref(), Some("admin.baru.id"));
    panda_licenses::change(noticed, details(Some("baru.id"))).await?;
    let moved = PandaLicense::find_or_fail(moved.id).await?;
    assert_eq!((moved.mismatched_at, moved.mismatched_host), (None, None));

    Ok(())
}

#[laravel::test]
async fn asking_too_often_is_refused_without_a_verdict(app: Application) -> laravel::Result<()> {
    // The allowance grows back with every moment that passes.
    app.freeze_time();
    let (_, key) = licensed("toko.id").await?;
    let (_, other) = licensed("lain.id").await?;
    let question = |key: &str| json!({ "key": key, "domain": "toko.id" });

    for _ in 0..30 {
        ask(&app, question(&key)).await.assert_ok();
    }
    let refused = ask(&app, question(&key)).await;
    refused.assert_too_many_requests();
    assert!(refused.json()["token"].is_null());
    ask(&app, question(&other)).await.assert_ok();

    // 32 so far, out of 120 for one address.
    for _ in 32..120 {
        ask(&app, json!({})).await.assert_unprocessable();
    }
    ask(&app, question(&other)).await.assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn where_a_key_is_used_is_remembered(app: Application) -> laravel::Result<()> {
    let (license, key) = licensed("toko.id").await?;

    answer(&app, &key, "admin.toko.id").await?;
    let seen = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(seen.last_checked_host.as_deref(), Some("admin.toko.id"));
    assert_eq!(seen.last_checked_version.as_deref(), Some("1.0.0"));
    assert!(seen.last_checked_at.is_some() && seen.mismatched_at.is_none());

    answer(&app, &key, &format!("{}.id", "x".repeat(400))).await?;
    let seen = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(seen.last_checked_host.as_deref(), Some("admin.toko.id"));
    assert!(seen.mismatched_at.is_some());
    assert_eq!(seen.mismatched_host.expect("a host").len(), 255);

    Ok(())
}

#[laravel::test]
async fn a_replaced_key_stops_and_the_new_one_works(app: Application) -> laravel::Result<()> {
    let (license, old) = licensed("toko.id").await?;

    let new = panda_licenses::replace_key(license).await?;

    assert_eq!(answer(&app, &old, "toko.id").await?["status"], "unknown");
    assert_eq!(answer(&app, &new, "toko.id").await?["status"], "active");

    Ok(())
}
