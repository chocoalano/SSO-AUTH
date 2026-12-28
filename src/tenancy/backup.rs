//! Encrypted dumps of one database at a time, tenant or central. Restoring always makes a new database, never overwrites.

use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::prelude::*;
use laravel::process::Process;
use laravel::{crypt, str};
use url::Url;

use crate::models::Tenant;
use crate::tenancy;

const KEPT: usize = 7;

fn directory(database: &str) -> PathBuf {
    match tenancy::settings().backup_path {
        Some(path) => PathBuf::from(path).join(database),
        None => laravel::config().app.storage_path(format!("app/backups/{database}")),
    }
}

/// The PostgreSQL tools take the password from the environment, where other users can't read it.
fn without_password(mut url: Url) -> (String, String) {
    let password = url.password().unwrap_or_default().to_owned();
    let _ = url.set_password(None);

    (url.into(), password)
}

pub async fn create(tenant: &Tenant) -> laravel::Result<PathBuf> {
    let database = tenancy::database_of(tenant)?;

    dump(tenancy::admin_url(Some(&database))?, &database).await
}

/// The database with the accounts, tenants and billing, without which no tenant can be reached.
pub async fn create_central() -> laravel::Result<PathBuf> {
    let url = tenancy::settings().database_url.or_abort(500)?;

    dump(Url::parse(&url)?, "central").await
}

async fn dump(url: Url, name: &str) -> laravel::Result<PathBuf> {
    let (url, password) = without_password(url);
    let dump = Process::new(["pg_dump", "--format=custom", "--dbname", url.as_str()])
        .env("PGPASSWORD", password)
        .timeout(10.minutes())
        .run()
        .await?
        .ensure_successful()?;

    let directory = directory(name);
    fs::create_dir_all(&directory)?;
    let file = directory.join(format!("{}.dump.enc", laravel::now().timestamp().as_millisecond()));
    fs::write(&file, crypt::encrypt_string(&STANDARD.encode(dump.output_bytes()))?)?;
    prune(&directory)?;

    Ok(file)
}

fn prune(directory: &Path) -> laravel::Result<()> {
    let mut files: Vec<PathBuf> = fs::read_dir(directory)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    files.sort();

    for old in files.iter().rev().skip(KEPT) {
        fs::remove_file(old)?;
    }

    Ok(())
}

/// Restores into a new database only the provisioner can open, and returns its name.
pub async fn restore(file: &Path) -> laravel::Result<String> {
    let dump = STANDARD.decode(crypt::decrypt_string(&fs::read_to_string(file)?)?)?;
    let database = tenancy::identifier(format!(
        "{}_restore_{}",
        tenancy::settings().prefix,
        str::random(12).to_lowercase()
    ))?;
    let server = tenancy::admin(None)?;

    for statement in [
        format!(r#"CREATE DATABASE "{database}""#),
        format!(r#"REVOKE ALL ON DATABASE "{database}" FROM PUBLIC"#),
    ] {
        server.query(AssertSqlSafe(statement)).unprepared().await?;
    }

    let (url, password) = without_password(tenancy::admin_url(Some(&database))?);
    Process::new([
        "pg_restore",
        "--no-owner",
        "--no-privileges",
        "--exit-on-error",
        "--dbname",
        url.as_str(),
    ])
    .env("PGPASSWORD", password)
    .input(dump)
    .timeout(10.minutes())
    .run()
    .await?
    .ensure_successful()?;

    Ok(database)
}
