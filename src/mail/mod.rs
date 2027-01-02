mod support_change_notice;

pub use support_change_notice::{SupportAlert, SupportChangeNotice};

use laravel::mail::Mailable;

#[derive(Mailable)]
#[mail(subject = "Verifikasi email akun {app_name} Anda")]
pub struct VerificationLink {
    pub app_name: String,
    pub name: String,
    pub url: String,
}

#[derive(Mailable)]
#[mail(subject = "Atur ulang password akun {app_name} Anda")]
pub struct PasswordResetLink {
    pub app_name: String,
    pub name: String,
    pub url: String,
}

#[derive(Mailable)]
#[mail(subject = "Anda diundang ke tenant di {app_name}")]
pub struct TenantInvitation {
    pub app_name: String,
    pub tenant: String,
    pub url: String,
}

/// An application invited them as an employee: one link makes the account and accepts.
#[derive(Mailable)]
#[mail(subject = "Aktifkan akun {app_name} Anda")]
pub struct EmployeeInvitation {
    pub app_name: String,
    pub tenant: String,
    pub application: String,
    pub name: String,
    pub url: String,
}

/// An application opened to someone who was already a member.
#[derive(Mailable)]
#[mail(subject = "Akses aplikasi baru di {app_name}")]
pub struct AccessGranted {
    pub app_name: String,
    pub tenant: String,
    pub application: String,
    pub name: String,
    pub url: String,
}

/// What an application did to people's access since the managers last heard.
#[derive(Mailable)]
#[mail(subject = "{application} mengubah akses di {tenant}")]
pub struct AppAccessDigest {
    pub app_name: String,
    pub tenant: String,
    pub application: String,
    pub granted: u64,
    pub revoked: u64,
    pub url: String,
}

/// Something about how the account is protected changed, which its owner should hear about.
#[derive(Mailable)]
#[mail(subject = "Keamanan akun {app_name} Anda")]
pub struct SecurityNotice {
    pub app_name: String,
    pub name: String,
    pub headline: String,
    pub detail: String,
}

/// Sent instead of a verification link when someone registers an address that already has an account.
#[derive(Mailable)]
#[mail(subject = "Anda sudah punya akun {app_name}")]
pub struct AccountExists {
    pub app_name: String,
    pub name: String,
    pub url: String,
    pub reset_url: String,
}

#[derive(Mailable)]
#[mail(subject = "Konfirmasi email baru akun {app_name} Anda")]
pub struct EmailChangeLink {
    pub app_name: String,
    pub name: String,
    pub url: String,
}

/// Something about a Panda Panel license or a payment for one.
#[derive(Mailable)]
#[mail(subject = "{headline}")]
pub struct PandaNotice {
    pub app_name: String,
    pub headline: String,
    pub name: String,
    pub detail: String,
    /// What the button says.
    pub action: String,
    pub url: String,
}
