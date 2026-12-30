use laravel::inertia::{self, Page, props};

use crate::actions::panda_terms;

/// Open to everyone, so that it can be read before making an account.
pub async fn show() -> laravel::Result<Page> {
    let terms = panda_terms::current().await?;

    Ok(inertia::render(
        "panda/Terms",
        props! { body => terms.body, since => terms.created_at },
    ))
}
