use std::path::Path;

use laravel::testing::prelude::*;

#[laravel::test]
async fn pages_are_told_the_application_name(app: Application) {
    app.get("/")
        .await
        .assert_see("Acme Suite menghubungkan")
        .assert_inertia()
        .equals("appName", "Acme Suite");

    // This page has a `name` of its own, the person's, which must not stand in for the product's.
    app.get("/auth/complete")
        .with_session(json!({ "social_pending": { "network": "tiktok", "id": "tt-9", "name": "Sari", "email": null } }))
        .await
        .assert_inertia()
        .equals("appName", "Acme Suite")
        .equals("name", "Sari");
}

#[test]
fn the_product_name_is_never_written_into_pages_or_messages() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for folder in ["src", "resources/js", "resources/views"] {
        search(&root.join(folder), &mut found);
    }

    assert!(found.is_empty(), "use APP_NAME instead:\n{}", found.join("\n"));
}

/// Lines naming the product outside a comment.
fn search(folder: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            search(&path, found);
            continue;
        }

        for (index, line) in std::fs::read_to_string(&path).unwrap_or_default().lines().enumerate() {
            let comment = ["//", "/*", "*", "{#"]
                .iter()
                .any(|start| line.trim_start().starts_with(start));
            if line.contains("ESAS") && !comment {
                found.push(format!("{}:{}: {}", path.display(), index + 1, line.trim()));
            }
        }
    }
}
