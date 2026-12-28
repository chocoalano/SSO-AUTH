use std::collections::BTreeMap;

use app::actions::{catalog as offer, tenants};
use app::models::{BusinessApp, Group, Tenant, User};
use app::support::catalog::{self, Catalog};
use laravel::testing::prelude::*;
use serde_json::json;

fn details(requires: &[&str]) -> offer::Details {
    offer::Details {
        area: "Arsip dokumen".to_owned(),
        summary: "Surat, kontrak, dan dokumen perusahaan.".to_owned(),
        group: Group::Operasional,
        requires: requires.iter().map(|code| (*code).to_owned()).collect(),
    }
}

async fn tenant(slug: &str) -> laravel::Result<(User, Tenant)> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, slug, slug).await?;

    Ok((owner, tenant))
}

async fn named(code: &str) -> laravel::Result<BusinessApp> {
    Ok(Catalog::load().await?.find(code).expect("in the catalog").clone())
}

#[laravel::test]
async fn the_catalog_starts_with_the_nine_applications_prerequisites_first(_app: Application) -> laravel::Result<()> {
    let apps = Catalog::load().await?;
    let codes: Vec<&str> = apps.all().iter().map(|app| app.code.as_str()).collect();

    assert_eq!(
        codes,
        ["HRMS", "FATMS", "GAMS", "ITMS", "MTCMS", "ERP", "INVMS", "CRM", "POS"]
    );
    let plan: Vec<&str> = apps
        .plan_for(apps.find("gams").expect("GAMS"))
        .iter()
        .map(|app| app.code.as_str())
        .collect();
    assert_eq!(plan, ["HRMS", "FATMS", "GAMS"]);

    Ok(())
}

#[laravel::test]
async fn a_new_application_can_be_activated_and_opened_like_the_others(app: Application) -> laravel::Result<()> {
    offer::add("dms", details(&["HRMS"])).await?;
    for level in ["user", "admin"] {
        app.assert_database_has("roles", json!({ "name": format!("dms.{level}"), "team_id": null }))
            .await;
    }
    let (owner, tenant) = tenant("maju-jaya").await?;

    let activated = tenants::activate(&tenant, "DMS").await?;

    assert_eq!(activated, ["HRMS", "DMS"]);
    let granting = tenants::granting(owner.id, "DMS").await?;
    assert_eq!(granting.len(), 1);
    assert_eq!(granting[0].2, ["dms.access", "dms.manage"]);

    Ok(())
}

#[laravel::test]
async fn a_code_that_is_taken_or_names_part_of_the_database_is_refused(_app: Application) -> laravel::Result<()> {
    for code in [
        "hrms",
        "core",
        "owner",
        "public",
        "platform",
        "pg1",
        "x",
        "dua kata",
        "1abc",
        "abcdefghijk",
    ] {
        assert!(offer::add(code, details(&[])).await.is_err(), "{code} was accepted");
    }
    assert!(
        offer::add("dms", details(&["XYZ"])).await.is_err(),
        "unknown prerequisite"
    );

    Ok(())
}

#[laravel::test]
async fn prerequisites_cannot_form_a_circle(_app: Application) -> laravel::Result<()> {
    assert!(offer::change(named("HRMS").await?, details(&["FATMS"])).await.is_err());
    assert!(offer::change(named("HRMS").await?, details(&["HRMS"])).await.is_err());

    Ok(())
}

#[laravel::test]
async fn prerequisites_are_fixed_while_a_tenant_uses_the_application(_app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant("maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;

    assert!(offer::change(named("HRMS").await?, details(&[])).await.is_ok());
    assert!(offer::change(named("FATMS").await?, details(&[])).await.is_ok());
    assert!(offer::change(named("HRMS").await?, details(&["POS"])).await.is_err());

    Ok(())
}

#[laravel::test]
async fn a_retired_application_stays_with_its_tenants_and_is_offered_to_nobody_else(
    app: Application,
) -> laravel::Result<()> {
    let (owner, old) = tenant("lama").await?;
    tenants::activate(&old, "pos").await?;

    offer::retire(named("POS").await?).await?;

    assert_eq!(tenants::granting(owner.id, "POS").await?.len(), 1);
    let (_, new) = tenant("baru").await?;
    assert!(tenants::activate(&new, "pos").await.is_err());
    app.get("/").await.assert_inertia().has_count("apps", 8);

    offer::restore(named("POS").await?).await?;
    tenants::activate(&new, "pos").await?;

    Ok(())
}

#[laravel::test]
async fn an_application_others_require_cannot_be_retired(_app: Application) -> laravel::Result<()> {
    assert!(offer::retire(named("HRMS").await?).await.is_err());

    Ok(())
}

#[laravel::test]
async fn dependency_cycles_are_detected(_app: Application) {
    let requires = BTreeMap::from([
        ("A".to_owned(), vec!["B".to_owned()]),
        ("B".to_owned(), vec!["A".to_owned()]),
    ]);

    assert!(catalog::order(&requires, "A").is_err());
}
