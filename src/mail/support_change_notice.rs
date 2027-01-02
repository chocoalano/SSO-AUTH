use laravel::mail::Mailable;

/// What support staff did to a tenant's data, or opened of it, told to the tenant's owners. It
/// carries no value of the tenant's: the table, how many rows, the ticket and the person only.
#[derive(Mailable)]
#[mail(subject = "Tim dukungan {app_name} mengakses data {tenant}")]
pub struct SupportChangeNotice {
    pub app_name: String,
    pub name: String,
    pub tenant: String,
    pub what: String,
    pub table: Option<String>,
    pub rows: Option<u64>,
    pub ticket: String,
    pub operator: String,
    pub when: String,
}

/// Something about support access that the support admins should look at.
#[derive(Mailable)]
#[mail(subject = "Peringatan dukungan: {headline}")]
pub struct SupportAlert {
    pub app_name: String,
    pub name: String,
    pub headline: String,
    pub detail: String,
}
