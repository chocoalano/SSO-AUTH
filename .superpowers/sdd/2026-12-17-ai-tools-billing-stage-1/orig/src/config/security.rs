use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Security {
    /// While on, tenant owners and admins must set up two-step verification to use the console.
    #[env("MFA_REQUIRED_FOR_ADMINS", default = false)]
    pub mfa_required_for_admins: bool,
    /// The load balancers in front of the application, as addresses or networks separated by
    /// commas. Without them every visitor looks like the load balancer.
    #[env("TRUSTED_PROXIES")]
    pub trusted_proxies: Option<String>,
}
