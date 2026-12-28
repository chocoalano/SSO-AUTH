//! The business applications of the ecosystem and what each one needs, shared by the console and
//! the landing page. They are kept in the database and managed from the superadmin panel.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::models::{BusinessApp, Group};

/// What a page needs to show one application.
#[derive(Serialize)]
pub struct Listing<'a> {
    pub code: &'a str,
    pub area: &'a str,
    pub summary: &'a str,
    pub group: Group,
    pub requires: &'a [String],
}

impl<'a> From<&'a BusinessApp> for Listing<'a> {
    fn from(app: &'a BusinessApp) -> Self {
        Listing {
            code: &app.code,
            area: &app.area,
            summary: &app.summary,
            group: app.category,
            requires: &app.requires,
        }
    }
}

/// Every application, each after the ones it requires.
pub struct Catalog(Vec<BusinessApp>);

impl Catalog {
    pub async fn load() -> laravel::Result<Self> {
        let apps = BusinessApp::query()
            .order_by(BusinessApp::position.asc())
            .order_by(BusinessApp::id.asc())
            .get()
            .await?;
        let requires = requirements(&apps);
        let mut codes: Vec<String> = Vec::new();

        for app in &apps {
            for code in order(&requires, &app.code)? {
                if !codes.contains(&code) {
                    codes.push(code);
                }
            }
        }

        Ok(Catalog(
            codes
                .iter()
                .filter_map(|code| apps.iter().find(|app| app.code == *code).cloned())
                .collect(),
        ))
    }

    pub fn all(&self) -> &[BusinessApp] {
        &self.0
    }

    /// The ones a tenant may still choose.
    pub fn offered(&self) -> impl Iterator<Item = &BusinessApp> {
        self.0.iter().filter(|app| !app.is_retired())
    }

    pub fn find(&self, code: &str) -> Option<&BusinessApp> {
        self.0.iter().find(|app| app.code.eq_ignore_ascii_case(code))
    }

    /// The application plus everything it depends on, prerequisites first.
    pub fn plan_for(&self, app: &BusinessApp) -> Vec<&BusinessApp> {
        // `load` refused any cycle already.
        order(&requirements(&self.0), &app.code)
            .unwrap_or_default()
            .iter()
            .filter_map(|code| self.find(code))
            .collect()
    }
}

/// Each application's code with the codes it requires directly.
pub fn requirements(apps: &[BusinessApp]) -> BTreeMap<String, Vec<String>> {
    apps.iter()
        .map(|app| (app.code.clone(), app.requires.to_vec()))
        .collect()
}

#[derive(Debug, thiserror::Error)]
#[error("applications depend on each other in a cycle through {0}")]
pub struct DependencyCycle(pub String);

/// Orders an application after everything it depends on, directly or not.
pub fn order(requires: &BTreeMap<String, Vec<String>>, code: &str) -> Result<Vec<String>, DependencyCycle> {
    fn visit(
        requires: &BTreeMap<String, Vec<String>>,
        code: &str,
        path: &mut Vec<String>,
        ordered: &mut Vec<String>,
    ) -> Result<(), DependencyCycle> {
        let Some(needed) = requires.get(code) else {
            return Ok(());
        };
        if ordered.iter().any(|done| done == code) {
            return Ok(());
        }
        if path.iter().any(|seen| seen == code) {
            return Err(DependencyCycle(code.to_owned()));
        }

        path.push(code.to_owned());
        for requirement in needed {
            visit(requires, requirement, path, ordered)?;
        }
        path.pop();
        ordered.push(code.to_owned());

        Ok(())
    }

    let mut ordered = Vec::new();
    visit(requires, code, &mut Vec::new(), &mut ordered)?;

    Ok(ordered)
}
