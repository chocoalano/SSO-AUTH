//! What a test run leaves on the database server is gone once the run is, however it ended.

use std::process::Command;
use std::thread;
use std::time::Duration;

use app::testing::{clean_up_after, tenant_prefix};
use laravel::str;

/// The test server, reached through the database every PostgreSQL server has.
fn server() -> String {
    let user = std::env::var("USER").unwrap_or_else(|_| "postgres".to_owned());

    format!("postgres://{user}@127.0.0.1/postgres")
}

fn psql(statement: &str) -> String {
    let output = Command::new("psql")
        .args([server().as_str(), "-v", "ON_ERROR_STOP=1", "-Atqc", statement])
        .output()
        .expect("psql runs");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn database(name: &str) -> bool {
    !psql(&format!("SELECT 1 FROM pg_database WHERE datname = '{name}'")).is_empty()
}

#[test]
fn the_databases_and_roles_of_a_run_are_dropped_once_it_ends_and_no_others() {
    // A run that is still going, and one that was killed before it could drop anything.
    let mut run = Command::new("sleep").arg("60").spawn().expect("a process");
    let mut killed = Command::new("true").spawn().expect("a process");
    killed.wait().expect("it ends");
    let own = tenant_prefix(run.id());
    let orphan = tenant_prefix(killed.id());
    let central = format!("janitor_{}", str::random(8).to_lowercase());
    let copies = [format!("{central}_unit_1"), format!("{central}_7")];
    // The database the copies are of is the developer's own, and stays.
    let bystanders = [central.clone(), format!("{central}_keep")];
    let tenants = [format!("{own}_tenant_1"), format!("{orphan}_tenant_1")];
    let role = format!("{own}_t1_app");
    for name in copies.iter().chain(&tenants).chain(&bystanders) {
        psql(&format!(r#"CREATE DATABASE "{name}""#));
    }
    psql(&format!(r#"CREATE ROLE "{role}""#));

    let pattern = format!("^{central}_(unit_)?[0-9]+$");
    let mut janitor = clean_up_after(&server(), &pattern, run.id()).expect("the janitor starts");
    thread::sleep(Duration::from_secs(2));
    assert!(database(&copies[0]) && database(&tenants[0]), "the run is still going");

    run.kill().expect("the run is stopped");
    run.wait().expect("it ends");
    janitor.wait().expect("the janitor finishes");

    let kept: Vec<bool> = bystanders.iter().map(|name| database(name)).collect();
    for name in &bystanders {
        psql(&format!(r#"DROP DATABASE IF EXISTS "{name}""#));
    }
    for name in copies.iter().chain(&tenants) {
        assert!(!database(name), "`{name}` is left behind");
    }
    let roles = psql(&format!("SELECT 1 FROM pg_roles WHERE rolname = '{role}'"));
    assert!(roles.is_empty(), "`{role}` is left behind");
    assert_eq!(kept, [true, true], "a database that is not a numbered copy was dropped");
}
