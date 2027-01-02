//! The named operations the platform may order a tenant's application to carry out, and what each
//! one takes. The catalog is data, checked here without a database: a parameter outside its shape
//! is refused before anything is signed.

use app::models::OperationRisk;
use app::tenancy::support::operation_catalog::{ParamKind, catalog, find, params_sha256, validate};
use serde_json::{Value, json};

/// The names the tenant application serves. The same list is in the application's own test
/// (`the_names_are_exactly_the_ones_the_platform_catalog_lists`); a name in one and not the other
/// is an operation that is refused or never reached.
const HRMS_SERVES: [&str; 5] = [
    "employees.role.add",
    "employees.role.remove",
    "employees.permission.grant",
    "employees.permission.revoke",
    "employees.access.revoke",
];

/// Which of them need a second person's agreement, as the tenant application serves them. The same
/// literal list is in the application's own test
/// (`the_approval_flags_are_exactly_the_ones_the_platform_catalog_lists`): an operation the platform
/// does not ask an agreement for and the application does is refused `approval_required` for good, and
/// the other way round it is run without the second person the platform meant to have.
const HRMS_ASKS_FOR_AGREEMENT: [(&str, bool); 5] = [
    ("employees.role.add", true),
    ("employees.role.remove", false),
    ("employees.permission.grant", true),
    ("employees.permission.revoke", false),
    ("employees.access.revoke", false),
];

/// The same object and hash as in the tenant application's `support_token_tests`.
const SHARED_PARAMS: &str = r#"{"employee_number":"E-001","role":"hr_manager"}"#;
const SHARED_HASH: &str = "2386c86ccd1fb3ade7f9a0c2ac72937a35bea5ad10b375f380d1840c9374671d";

fn spec(name: &str) -> &'static app::tenancy::support::operation_catalog::OperationSpec {
    find(name).unwrap_or_else(|| panic!("{name} is in the catalog"))
}

fn complaints(name: &str, params: &Value) -> Vec<(String, String)> {
    validate(spec(name), params).expect_err("the params should be refused")
}

fn fields(complaints: &[(String, String)]) -> Vec<&str> {
    let mut names: Vec<&str> = complaints.iter().map(|(field, _)| field.as_str()).collect();
    names.sort_unstable();

    names
}

#[test]
fn every_operation_has_a_label_typed_params_a_risk_and_an_approval_rule() {
    assert!(!catalog().is_empty());

    for operation in catalog() {
        assert!(!operation.name.is_empty());
        assert!(!operation.label.trim().is_empty(), "{} has no label", operation.name);
        assert_eq!(operation.app, "hrms");
        assert!(!operation.params.is_empty(), "{} takes nothing", operation.name);
        assert!(
            operation
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '.' || c == '_'),
            "{} is not a plain name",
            operation.name
        );
        for param in operation.params {
            assert!(!param.name.is_empty() && !param.label.trim().is_empty());
        }
        if let Some(ParamKind::OneOf(choices)) = operation
            .params
            .iter()
            .map(|param| &param.kind)
            .find(|kind| matches!(kind, ParamKind::OneOf(_)))
        {
            assert!(!choices.is_empty());
        }
    }

    let expected = [
        ("employees.role.add", OperationRisk::High, true),
        ("employees.role.remove", OperationRisk::Medium, false),
        ("employees.permission.grant", OperationRisk::High, true),
        ("employees.permission.revoke", OperationRisk::Medium, false),
        ("employees.access.revoke", OperationRisk::Medium, false),
    ];
    for (name, risk, approval) in expected {
        let operation = spec(name);
        assert_eq!((operation.risk, operation.approval), (risk, approval), "{name}");
    }

    let names: Vec<&str> = catalog().iter().map(|operation| operation.name).collect();
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "a name is listed twice");
}

#[test]
fn the_catalog_names_are_exactly_the_ones_hrms_serves() {
    let mut listed: Vec<&str> = catalog().iter().map(|operation| operation.name).collect();
    let mut served = HRMS_SERVES.to_vec();
    listed.sort_unstable();
    served.sort_unstable();

    assert_eq!(listed, served);
    for name in HRMS_SERVES {
        assert!(find(name).is_some(), "{name}");
    }
    for unknown in [
        "",
        "employees",
        "employees.role",
        "employees.role.add ",
        "Employees.Role.Add",
        "employees.access.invite",
    ] {
        assert!(find(unknown).is_none(), "{unknown:?} is not an operation");
    }
}

#[test]
fn risky_operations_need_approval() {
    assert!(spec("employees.role.add").approval);
    assert!(spec("employees.permission.grant").approval);

    for operation in catalog() {
        if operation.risk == OperationRisk::High {
            assert!(
                operation.approval,
                "{} is high risk and needs no approval",
                operation.name
            );
        }
    }
    for lowering in [
        "employees.role.remove",
        "employees.permission.revoke",
        "employees.access.revoke",
    ] {
        assert!(!spec(lowering).approval, "{lowering} only takes rights away");
    }
}

#[test]
fn a_valid_param_set_comes_back_in_its_canonical_form() {
    let valid = validate(
        spec("employees.role.add"),
        &json!({ "role": "hr_manager", "employee_number": "E-001" }),
    )
    .expect("valid");

    assert_eq!(valid, json!({ "employee_number": "E-001", "role": "hr_manager" }));
    assert_eq!(
        validate(spec("employees.access.revoke"), &json!({ "employee_number": "E-001" })).expect("valid"),
        json!({ "employee_number": "E-001" })
    );
    assert_eq!(
        validate(
            spec("employees.permission.grant"),
            &json!({ "employee_number": "E-001", "permission": "employees.view" })
        )
        .expect("valid"),
        json!({ "employee_number": "E-001", "permission": "employees.view" })
    );
}

#[test]
fn unknown_keys_are_refused() {
    let found = complaints(
        "employees.role.remove",
        &json!({ "employee_number": "E-001", "role": "employee", "tenant": "lain", "is_admin": true }),
    );

    assert_eq!(fields(&found), ["is_admin", "tenant"]);
    for (_, message) in &found {
        assert!(message.contains("tidak dikenal"), "{message}");
    }

    // Not an object at all.
    for not_an_object in [json!(null), json!([]), json!("E-001"), json!(7)] {
        let found = complaints("employees.access.revoke", &not_an_object);
        assert!(!found.is_empty(), "{not_an_object}");
    }
}

#[test]
fn a_missing_or_mistyped_param_is_refused() {
    let missing = complaints("employees.role.add", &json!({ "employee_number": "E-001" }));
    assert_eq!(fields(&missing), ["role"]);

    let empty = complaints("employees.role.add", &json!({}));
    assert_eq!(fields(&empty), ["employee_number", "role"]);

    for wrong in [
        json!(7),
        json!(true),
        json!(null),
        json!(["E-001"]),
        json!({ "a": 1 }),
        json!(1.5),
    ] {
        let found = complaints("employees.access.revoke", &json!({ "employee_number": wrong }));
        assert_eq!(fields(&found), ["employee_number"], "{wrong}");
    }
}

#[test]
fn an_employee_number_with_edge_spaces_or_over_64_characters_is_refused() {
    for number in [
        "",
        " ",
        " E-001",
        "E-001 ",
        "\tE-001",
        "E-001\n",
        "E\n001",
        "E\u{0}001",
        &"A".repeat(65),
    ] {
        let found = complaints("employees.access.revoke", &json!({ "employee_number": number }));
        assert_eq!(fields(&found), ["employee_number"], "{number:?}");
    }

    for number in ["E-001", "E 001", "1", &"A".repeat(64), "karyawan/2024-01", "Ünal-7"] {
        assert!(
            validate(spec("employees.access.revoke"), &json!({ "employee_number": number })).is_ok(),
            "{number:?}"
        );
    }
    // Sixty-four characters, not sixty-four bytes.
    assert!(
        validate(
            spec("employees.access.revoke"),
            &json!({ "employee_number": "é".repeat(64) })
        )
        .is_ok()
    );
}

#[test]
fn a_role_outside_the_list_is_refused() {
    for operation in ["employees.role.add", "employees.role.remove"] {
        for role in [
            "admin",
            "owner",
            "Employee",
            "employee ",
            "hr",
            "",
            "hr_manager,admin",
            "*",
        ] {
            let found = complaints(operation, &json!({ "employee_number": "E-001", "role": role }));
            assert_eq!(fields(&found), ["role"], "{operation} {role:?}");
        }
        for role in ["employee", "hr_officer", "hr_manager"] {
            assert!(validate(spec(operation), &json!({ "employee_number": "E-001", "role": role })).is_ok());
        }
    }
}

#[test]
fn a_permission_must_have_the_shape_of_a_permission_name() {
    for operation in ["employees.permission.grant", "employees.permission.revoke"] {
        for permission in [
            "",
            " employees.view",
            "Employees.View",
            "employees..view",
            ".employees",
            "employees.",
            "employees view",
            "employees.view; DROP TABLE roles",
            "*",
            "employees.view\n",
            &"a".repeat(101),
        ] {
            let found = complaints(
                operation,
                &json!({ "employee_number": "E-001", "permission": permission }),
            );
            assert_eq!(fields(&found), ["permission"], "{operation} {permission:?}");
        }
        for permission in ["employees.view", "leave_requests.approve", "attendance", "a.b.c"] {
            assert!(
                validate(
                    spec(operation),
                    &json!({ "employee_number": "E-001", "permission": permission })
                )
                .is_ok(),
                "{permission}"
            );
        }
    }
}

#[test]
fn params_sha256_ignores_key_order_and_matches_the_shared_vector() {
    let shared: Value = serde_json::from_str(SHARED_PARAMS).unwrap();
    assert_eq!(params_sha256(&shared), SHARED_HASH);

    let reordered: Value = serde_json::from_str(r#"{ "role": "hr_manager", "employee_number": "E-001" }"#).unwrap();
    assert_eq!(
        params_sha256(&reordered),
        SHARED_HASH,
        "key order and spacing do not matter"
    );

    let changed = json!({ "employee_number": "E-002", "role": "hr_manager" });
    assert_ne!(params_sha256(&changed), SHARED_HASH);
    let other_role = json!({ "employee_number": "E-001", "role": "hr_officer" });
    assert_ne!(params_sha256(&other_role), SHARED_HASH);

    // Escapes and nesting are canonical too.
    let nested_a: Value = serde_json::from_str(r#"{"b":{"y":1,"x":"é"},"a":[1,2]}"#).unwrap();
    let nested_b: Value = serde_json::from_str(r#"{"a":[1,2],"b":{"x":"é","y":1}}"#).unwrap();
    assert_eq!(params_sha256(&nested_a), params_sha256(&nested_b));
    assert_eq!(params_sha256(&shared).len(), 64);
}

#[test]
fn the_catalog_flags_are_exactly_the_ones_hrms_serves() {
    assert_eq!(catalog().len(), HRMS_ASKS_FOR_AGREEMENT.len());

    for (name, hrms_asks) in HRMS_ASKS_FOR_AGREEMENT {
        assert_eq!(spec(name).approval, hrms_asks, "{name}");
    }
    let mut ours: Vec<&str> = catalog().iter().map(|operation| operation.name).collect();
    let mut theirs: Vec<&str> = HRMS_ASKS_FOR_AGREEMENT.iter().map(|(name, _)| *name).collect();
    ours.sort_unstable();
    theirs.sort_unstable();
    assert_eq!(ours, theirs);
}

#[test]
fn every_operation_that_needs_approval_is_at_least_medium_risk() {
    for operation in catalog().iter().filter(|operation| operation.approval) {
        assert_ne!(
            operation.risk,
            OperationRisk::Low,
            "{} asks for a second person and is called harmless",
            operation.name
        );
    }
    // And the ones that raise rights are the ones that ask, so that a new one is a decision.
    assert!(catalog().iter().any(|operation| operation.approval));
}
