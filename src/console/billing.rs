use laravel::console::{Console, command};

use crate::actions::billing;
use crate::models::AppPrice;
use crate::support::catalog::Catalog;

/// Set what an application costs per month, in rupiah. Zero makes it free.
#[command("billing:price")]
async fn price(
    app: String,
    amount: i64,
    /// Monthly quota, needed by an application with a billing page.
    #[arg(long)]
    credits: Option<i64>,
    console: &mut Console,
) -> laravel::Result<()> {
    let apps = Catalog::load().await?;
    let Some(app) = apps.find(&app) else {
        console.error(format!("Aplikasi `{app}` tidak dikenal."));

        return Err(laravel::abort(404));
    };

    if credits.is_some_and(|credits| credits < 0) {
        console.error("Kuota tidak boleh negatif.");

        return Err(laravel::abort(422));
    }

    billing::set_terms(&app.code, amount, credits).await?;
    console.line(match amount {
        ..=0 => format!("{} sekarang gratis.", app.code),
        _ => format!("{}: Rp{amount} per bulan.", app.code),
    });
    if !billing::enforced() {
        console.line("BILLING_PAYMENTS_ENABLED masih mati, jadi belum ada yang ditagih.");
    }

    Ok(())
}

/// List application prices.
#[command("billing:prices")]
async fn list(console: &mut Console) -> laravel::Result<()> {
    let prices = AppPrice::query().get().await?;

    for app in Catalog::load().await?.all() {
        match prices.iter().find(|price| price.app_code == app.code) {
            Some(price) => console.line(format!("{}: Rp{} per bulan", app.code, price.monthly_amount)),
            None => console.line(format!("{}: gratis", app.code)),
        }
    }

    Ok(())
}
