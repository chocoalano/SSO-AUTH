use laravel::config::Section;

/// Selling licenses for the Panda Panel package.
#[derive(Debug, Clone, Section)]
pub struct Panda {
    /// Whether licenses may be sold for real money. Trying it out in Midtrans' sandbox doesn't need it.
    #[env("PANDA_SALES_OPEN", default = false)]
    pub sales_open: bool,
    /// Who the buyer has a contract with, as the terms must say.
    #[env("PANDA_SELLER_NAME")]
    pub seller_name: Option<String>,
    #[env("PANDA_SELLER_ADDRESS")]
    pub seller_address: Option<String>,
    #[env("PANDA_SELLER_EMAIL")]
    pub seller_email: Option<String>,
    #[env("PANDA_SELLER_PHONE")]
    pub seller_phone: Option<String>,
}

impl Panda {
    pub fn names_its_seller(&self) -> bool {
        self.seller_name.is_some()
            && self.seller_address.is_some()
            && self.seller_email.is_some()
            && self.seller_phone.is_some()
    }
}
