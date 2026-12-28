use laravel::auth::Auth;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};

use crate::models::User;
use crate::support::catalog::{Catalog, Listing};

pub async fn show(auth: Auth<User>) -> laravel::Result<Page> {
    let description = format!(
        "{} menghubungkan aplikasi SDM, keuangan, gudang, sampai kasir dengan satu akun dan satu kali masuk.",
        laravel::config().app.name
    );
    head::merge(
        Head::new()
            .title("Satu akun untuk seluruh perusahaan")
            .description(description),
    );

    let catalog = Catalog::load().await?;
    let apps: Vec<Listing> = catalog.offered().map(Listing::from).collect();

    Ok(inertia::render(
        "Welcome",
        props! {
            apps => apps,
            signedIn => auth.check().await?,
        },
    ))
}
