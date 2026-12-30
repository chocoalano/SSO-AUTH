use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

pub struct HandleInertiaRequests;

/// Whether pages with secrets may ask the browser to encrypt its history. Over plain HTTP a browser
/// can't, and Inertia then never opens the page nor any after it.
pub fn can_encrypt_history() -> bool {
    laravel::config().app.url.starts_with("https://")
}

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        Ok(props! {
            appName => laravel::config().app.name.clone(),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
