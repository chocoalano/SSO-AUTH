use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken};
use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: u64,
    /// The identifier other applications know this user by. It never changes.
    #[default]
    pub public_id: Uuid,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub suspended_at: Option<Timestamp>,
    /// Set only from the terminal; it opens the superadmin panel.
    #[serde(skip)]
    pub superadmin_at: Option<Timestamp>,
    /// What the person may do in support access to tenants' databases. Set only from the terminal,
    /// and unrelated to being a superadmin.
    #[serde(skip)]
    pub support_role: Option<SupportRole>,
    /// Present from the moment setup starts; it protects nothing until confirmed.
    #[serde(skip)]
    pub two_factor_secret: Option<Encrypted<String>>,
    pub two_factor_confirmed_at: Option<Timestamp>,
    /// Fingerprints of the codes not yet used.
    #[serde(skip)]
    pub two_factor_recovery_codes: Option<Json<Vec<String>>>,
    /// The time step of the last accepted code, so a code works only once.
    #[serde(skip)]
    pub two_factor_last_step: Option<i64>,
    /// An address the user asked to move to, until they open the link sent to it.
    pub pending_email: Option<String>,
    #[serde(skip)]
    pub email_change_hash: Option<String>,
    #[serde(skip)]
    pub email_change_expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl User {
    pub fn is_suspended(&self) -> bool {
        self.suspended_at.is_some()
    }

    pub fn is_superadmin(&self) -> bool {
        self.superadmin_at.is_some()
    }

    pub fn has_two_factor(&self) -> bool {
        self.two_factor_confirmed_at.is_some()
    }

    pub fn is_support(&self) -> bool {
        self.support_role.is_some()
    }
}

/// What a member of the support team may do. Each role includes those before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SupportRole {
    /// Opens sessions and proposes changes.
    Operator,
    /// Approves what someone else proposed.
    Approver,
    /// Manages the roles and sees every record.
    Admin,
}

impl SupportRole {
    pub fn at_least(self, minimum: SupportRole) -> bool {
        self >= minimum
    }

    pub fn name(self) -> &'static str {
        match self {
            SupportRole::Operator => "operator",
            SupportRole::Approver => "approver",
            SupportRole::Admin => "admin",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [SupportRole::Operator, SupportRole::Approver, SupportRole::Admin]
            .into_iter()
            .find(|role| role.name() == name.to_lowercase())
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }

    pub fn with_two_factor(self, secret: &str) -> Self {
        let secret = secret.to_owned();

        self.state(move |user, _| {
            user.two_factor_secret(secret.clone())
                .two_factor_confirmed_at(laravel::now())
        })
    }

    pub fn superadmin(self) -> Self {
        self.state(|user, _| user.superadmin_at(laravel::now()))
    }

    pub fn support(self, role: SupportRole) -> Self {
        self.state(move |user, _| user.support_role(role))
    }

    pub fn suspended(self) -> Self {
        self.state(|user, _| user.suspended_at(laravel::now()))
    }
}
