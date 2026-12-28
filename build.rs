fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=database/tenant/core");
    println!("cargo::rerun-if-changed=../HRMS/database/tenant");
    println!("cargo::rerun-if-changed=tests/fixtures/apps");
    println!("cargo::rerun-if-changed=database/schema");
}
