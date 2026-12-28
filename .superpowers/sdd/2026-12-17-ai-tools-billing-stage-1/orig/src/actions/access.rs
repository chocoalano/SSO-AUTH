//! Which of a tenant's applications each person may open, kept as roles whose team is the tenant.
//! What someone may do inside an application is that application's own business.

use std::collections::BTreeMap;

use laravel::container::Inject;
use laravel::db;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use spatie_permission::{Registrar, Scope, Subject, TeamRole};

use crate::models::User;

const GUARD: &str = "web";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    None,
    User,
    Admin,
}

impl Level {
    fn role(self, app_code: &str) -> Option<String> {
        let name = match self {
            Level::None => return None,
            Level::User => "user",
            Level::Admin => "admin",
        };

        Some(format!("{}.{name}", app_code.to_lowercase()))
    }
}

/// The applications someone may open in a tenant, by application code.
pub type Access = BTreeMap<String, Level>;

pub async fn set(tenant_id: u64, user_id: u64, app_code: &str, level: Level) -> laravel::Result<()> {
    let registrar = registrar().await?;
    let person = registrar.user(subject(user_id).for_team(tenant_id))?;

    db::transaction(async |_| {
        for other in [Level::User, Level::Admin].into_iter().filter_map(|l| l.role(app_code)) {
            person.remove_role(other).await?;
        }

        if let Some(role) = level.role(app_code) {
            person.assign_role(role).await?;
        }

        Ok(())
    })
    .await
}

/// Takes away every application, for someone leaving the tenant.
pub async fn clear(tenant_id: u64, user_id: u64) -> laravel::Result<()> {
    registrar()
        .await?
        .user(subject(user_id).for_team(tenant_id))?
        .sync_roles(Vec::<String>::new())
        .await
}

/// What a person holds for one application, such as `hrms.access`. Empty means the door is shut.
pub async fn permissions(tenant_id: u64, user_id: u64, app_code: &str) -> laravel::Result<Vec<String>> {
    let prefix = format!("{}.", app_code.to_lowercase());
    let held = registrar()
        .await?
        .user(subject(user_id).for_team(tenant_id))?
        .get_all_permissions()
        .await?;
    let mut names: Vec<String> = held
        .into_iter()
        .map(|permission| permission.name)
        .filter(|name| name.starts_with(&prefix))
        .collect();
    names.sort();

    Ok(names)
}

pub fn allows_opening(permissions: &[String]) -> bool {
    permissions.iter().any(|name| name.ends_with(".access"))
}

pub fn level_of(permissions: &[String]) -> Level {
    if permissions.iter().any(|name| name.ends_with(".manage")) {
        Level::Admin
    } else if allows_opening(permissions) {
        Level::User
    } else {
        Level::None
    }
}

/// Everyone's applications in one tenant, by user, read in one go.
pub async fn of_members(tenant_id: u64, user_ids: Vec<u64>) -> laravel::Result<BTreeMap<u64, Access>> {
    let team = tenant_id.to_string();
    let scope = Scope {
        guard: GUARD,
        team: Some(&team),
    };
    let people = registrar()
        .await?
        .models_with_relations(&scope, User::query().filter(User::id.is_in(user_ids)))
        .await?;

    Ok(people
        .into_iter()
        .map(|person| {
            let access = person
                .roles
                .iter()
                .filter_map(|role| role.name.split_once('.'))
                .map(|(code, level)| {
                    let level = if level == "admin" { Level::Admin } else { Level::User };

                    (code.to_uppercase(), level)
                })
                .collect();

            (person.model.id, access)
        })
        .collect())
}

fn subject(user_id: u64) -> Subject {
    Subject::new(<User as laravel::model::Model>::META.morph, user_id, GUARD)
}

async fn registrar() -> laravel::Result<Inject<Registrar<TeamRole>>> {
    laravel::resolve::<Registrar<TeamRole>>().await
}
