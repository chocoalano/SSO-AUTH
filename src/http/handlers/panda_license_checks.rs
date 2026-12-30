//! What the Panda Panel package asks about the key in its application's `.env`.

use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde_json::json;

use crate::actions::oauth::fingerprint;
use crate::actions::panda_licenses;

#[laravel::input]
#[validate(anyone)]
pub struct Question {
    #[validate(required)]
    key: String,
    /// The host the application is opened at.
    #[validate(required)]
    domain: String,
    /// The package's own version.
    version: Option<String>,
}

pub async fn store(Valid(question): Valid<Question>) -> laravel::Result<Response> {
    let key = question.key.trim();
    rate_limit::attempt(&format!("panda-license:{}", fingerprint(key)), Limit::per_minute(30)).await??;

    let token = panda_licenses::check(key, &question.domain, question.version.as_deref()).await?;

    Ok(Json(json!({ "token": token }))
        .with_header("cache-control", "no-store")
        .into_response())
}
