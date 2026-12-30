use laravel::console::{Console, command};

use crate::actions::panda_signing;
use crate::models::KeyRole;
use crate::support::jws;

/// Print the public keys a release of the Panda Panel package has to carry.
#[command("panda:public-keys")]
async fn public_keys(console: &mut Console) -> laravel::Result<()> {
    for key in panda_signing::keys().await? {
        let role = match key.role {
            Some(KeyRole::Active) => "aktif",
            _ => "cadangan",
        };
        console.line(format!("{}  ({role})", key.kid));
        console.line(jws::public_pem(&key.private_key)?);
    }
    console.info("Tanam kedua kunci ini di package sebelum merilisnya.");

    Ok(())
}

/// Sign license answers with the standby key, and make a new standby.
#[command("panda:rotate-key")]
async fn rotate_key(console: &mut Console) -> laravel::Result<()> {
    let keys = panda_signing::keys().await?;
    console.warn(format!(
        "Kunci cadangan {} akan menjadi kunci aktif. Package yang tidak memuatnya menolak semua izin baru, dan \
         panel pembelinya terkunci dalam 14 hari.",
        keys[1].kid
    ));
    if !console
        .confirm("Apakah semua versi package yang masih dipakai pembeli sudah memuat kunci cadangan itu?")
        .default(false)
        .await?
    {
        return Err(laravel::Error::msg("Kunci tidak diganti."));
    }

    let active = panda_signing::rotate().await?;
    console.success(format!("Kunci lisensi aktif sekarang: {}", active.kid));
    console.warn(
        "Rilis package dengan keluaran panda:public-keys yang baru. Package lama tidak mengenal kunci cadangan ini.",
    );

    Ok(())
}
