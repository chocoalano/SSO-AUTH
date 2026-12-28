use laravel::prelude::*;
use serde_json::Value;
use url::Url;

#[laravel::input]
#[validate(anyone)]
pub struct AppleAnswer {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    user: Option<String>,
}

/// Apple posts from its own site, so the browser leaves our session cookie behind. This route
/// touches no session and sends the browser back to us with a plain visit, which carries it.
pub async fn store(Valid(answer): Valid<AppleAnswer>) -> laravel::Result<Redirect> {
    let mut url = Url::parse(&laravel::url::to("/auth/apple/callback"))
        .map_err(|error| laravel::auth::social::Error::Provider(error.to_string()))?;
    let name = answer.user.as_deref().and_then(full_name);

    for (key, value) in [
        ("code", answer.code),
        ("state", answer.state),
        ("error", answer.error),
        ("name", name),
    ] {
        if let Some(value) = value {
            url.query_pairs_mut().append_pair(key, &value);
        }
    }

    Ok(Redirect::to(String::from(url)).status(303))
}

fn full_name(user: &str) -> Option<String> {
    let user: Value = serde_json::from_str(user).ok()?;
    let name = [&user["name"]["firstName"], &user["name"]["lastName"]]
        .into_iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(" ");

    (!name.is_empty()).then_some(name)
}
