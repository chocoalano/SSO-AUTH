//! The named operations the platform may order a tenant's application to carry out. Each one is a
//! name, the parameters it takes and their shape, how much harm it could do, and whether a second
//! person must agree first. The catalog is data: what is not in it cannot be signed.
//!
//! The tenant application serves the same names and checks the same shapes again, for a token that
//! reaches it is never taken on the platform's word for the parameters alone.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::models::OperationRisk;

const LONGEST_EMPLOYEE_NUMBER: usize = 64;
const LONGEST_SLUG: usize = 100;

/// The roles an operation may add or remove: the ones the tenant application creates for every
/// tenant.
const ROLES: &[&str] = &["employee", "hr_officer", "hr_manager"];

pub struct OperationSpec {
    /// The name the order carries and the application serves.
    pub name: &'static str,
    pub label: &'static str,
    pub app: &'static str,
    pub params: &'static [ParamSpec],
    pub risk: OperationRisk,
    /// Whether a second person must have agreed to these very parameters.
    pub approval: bool,
}

pub struct ParamSpec {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: ParamKind,
}

#[derive(Clone, Copy)]
pub enum ParamKind {
    /// The number a company gave an employee: 1 to 64 characters, no space at either end.
    EmployeeNumber,
    OneOf(&'static [&'static str]),
    /// A dotted lower-case name such as `employees.view`.
    Slug,
}

const EMPLOYEE: ParamSpec = ParamSpec {
    name: "employee_number",
    label: "Nomor karyawan",
    kind: ParamKind::EmployeeNumber,
};
const ROLE: ParamSpec = ParamSpec {
    name: "role",
    label: "Peran",
    kind: ParamKind::OneOf(ROLES),
};
const PERMISSION: ParamSpec = ParamSpec {
    name: "permission",
    label: "Izin",
    kind: ParamKind::Slug,
};

static CATALOG: [OperationSpec; 5] = [
    OperationSpec {
        name: "employees.role.add",
        label: "Tambah peran karyawan",
        app: "hrms",
        params: &[EMPLOYEE, ROLE],
        risk: OperationRisk::High,
        approval: true,
    },
    OperationSpec {
        name: "employees.role.remove",
        label: "Cabut peran karyawan",
        app: "hrms",
        params: &[EMPLOYEE, ROLE],
        risk: OperationRisk::Medium,
        approval: false,
    },
    OperationSpec {
        name: "employees.permission.grant",
        label: "Beri izin karyawan",
        app: "hrms",
        params: &[EMPLOYEE, PERMISSION],
        risk: OperationRisk::High,
        approval: true,
    },
    OperationSpec {
        name: "employees.permission.revoke",
        label: "Cabut izin karyawan",
        app: "hrms",
        params: &[EMPLOYEE, PERMISSION],
        risk: OperationRisk::Medium,
        approval: false,
    },
    OperationSpec {
        name: "employees.access.revoke",
        label: "Cabut akses karyawan",
        app: "hrms",
        params: &[EMPLOYEE],
        risk: OperationRisk::Medium,
        approval: false,
    },
];

pub fn catalog() -> &'static [OperationSpec] {
    &CATALOG
}

pub fn find(name: &str) -> Option<&'static OperationSpec> {
    CATALOG.iter().find(|operation| operation.name == name)
}

/// The parameters as the order will carry them, or what is wrong with them, one complaint per
/// field in Indonesian. A key the operation does not take is refused, not ignored.
pub fn validate(spec: &OperationSpec, params: &Value) -> Result<Value, Vec<(String, String)>> {
    let Some(given) = params.as_object() else {
        return Err(vec![(
            "params".to_owned(),
            "Parameter harus berupa isian bernama.".to_owned(),
        )]);
    };

    let mut complaints = Vec::new();
    let mut valid = Map::new();

    for param in spec.params {
        match given.get(param.name) {
            None => complaints.push(complaint(param, "wajib diisi.")),
            Some(Value::String(value)) => match check(&param.kind, value) {
                Ok(()) => {
                    valid.insert(param.name.to_owned(), Value::String(value.clone()));
                }
                Err(why) => complaints.push(complaint(param, &why)),
            },
            Some(_) => complaints.push(complaint(param, "harus berupa teks.")),
        }
    }
    for key in given.keys() {
        if !spec.params.iter().any(|param| param.name == key) {
            complaints.push((key.clone(), "Isian ini tidak dikenal oleh operasi ini.".to_owned()));
        }
    }

    if complaints.is_empty() {
        Ok(Value::Object(valid))
    } else {
        Err(complaints)
    }
}

fn complaint(param: &ParamSpec, why: &str) -> (String, String) {
    (param.name.to_owned(), format!("{} {why}", param.label))
}

fn check(kind: &ParamKind, value: &str) -> Result<(), String> {
    match kind {
        ParamKind::EmployeeNumber => {
            let length = value.chars().count();
            if length == 0 || length > LONGEST_EMPLOYEE_NUMBER {
                Err("harus 1 sampai 64 karakter.".to_owned())
            } else if value != value.trim() || value.chars().any(char::is_control) {
                Err("tidak boleh diawali atau diakhiri spasi, dan tidak boleh memuat karakter kendali.".to_owned())
            } else {
                Ok(())
            }
        }
        ParamKind::OneOf(choices) => {
            if choices.contains(&value) {
                Ok(())
            } else {
                Err(format!("harus salah satu dari: {}.", choices.join(", ")))
            }
        }
        ParamKind::Slug => {
            if is_slug(value) {
                Ok(())
            } else {
                Err("harus berbentuk nama izin, misalnya employees.view.".to_owned())
            }
        }
    }
}

/// `[a-z_]+(\.[a-z_]+)*`, no longer than 100 characters.
fn is_slug(value: &str) -> bool {
    value.len() <= LONGEST_SLUG
        && value
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'_'))
}

/// The SHA-256 of the parameters as canonical JSON, in lower-case hexadecimal: keys in order, no
/// space anywhere. The tenant application computes the same from the body it receives, so an order
/// signed for one set of parameters cannot be used with another.
pub fn params_sha256(params: &Value) -> String {
    let mut canonical = String::new();
    write_canonical(params, &mut canonical);

    Sha256::digest(canonical.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (position, key) in keys.into_iter().enumerate() {
                if position > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                write_canonical(&map[key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (position, item) in items.iter().enumerate() {
                if position > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        scalar => out.push_str(&scalar.to_string()),
    }
}
