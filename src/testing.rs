use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use laravel::Application;
use laravel::db;
use laravel::foundation::ApplicationBuilder;

use crate::config::tenancy::Tenancy;
use crate::tenancy::migrator::TenantMigrations;

/// The password every tenant's runtime roles share in tests.
pub const SHARED_PASSWORD: &str = "test-shared-runtime-password-0001";

/// The password of the support login of one mode in tests.
pub fn support_password(mode: &str) -> String {
    format!("test-support-{mode}-login-password-01")
}

/// The name of the login that signs in for support sessions of one mode.
pub fn support_login(prefix: &str, mode: &str) -> String {
    format!("{prefix}_support_{mode}_login")
}

/// The start of the names of one application's tenant databases and roles. It carries the process
/// that made them, so that what a killed run left can be told from what a running one uses. It is
/// short enough for `<prefix>_t<tenant>_support_pii` to stay within the 63 characters of a name.
pub fn tenant_prefix(run: u32) -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);

    format!("esastest_{run:06x}{:02x}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// The address the support login of one mode signs in with on the test server, whose own is the
/// one `url` names.
fn support_url(url: &str, prefix: &str, mode: &str) -> Option<String> {
    let mut url = url::Url::parse(url).ok()?;
    url.set_username(&support_login(prefix, mode)).ok()?;
    url.set_password(Some(&support_password(mode))).ok()?;

    Some(url.into())
}

/// Waits for the run, then drops its tenant databases and roles, those of runs that are gone, and,
/// when nothing is connected to them, the databases matching `$2`. When `cargo` started the run it
/// waits for `cargo`, so that the test binaries share the copies instead of each rebuilding them.
const JANITOR: &str = r#"
server=$1 copies=$2 run=$3
parent=$(ps -o ppid= -p "$run" 2>/dev/null | tr -d ' ')
case $(ps -o comm= -p "${parent:-0}" 2>/dev/null) in *cargo) run=$parent ;; esac
while kill -0 "$run" 2>/dev/null; do sleep 1; done
sleep 1
query() { psql "$server" -XAtqc "$1"; }
gone() {
    owner=$(printf %.6s "${1#esastest_}")
    case $owner in *[!0-9a-f]* | "") return 1 ;; esac
    ! kill -0 "$(printf %d "0x$owner")" 2>/dev/null
}
for name in $(query "SELECT datname FROM pg_database WHERE starts_with(datname, 'esastest_')"); do
    gone "$name" && query "DROP DATABASE \"$name\" WITH (FORCE)"
done
for name in $(query "SELECT rolname FROM pg_roles WHERE starts_with(rolname, 'esastest_')"); do
    gone "$name" && query "DROP ROLE \"$name\""
done
if [ "$(query "SELECT count(*) FROM pg_stat_activity WHERE datname ~ '$copies'")" = 0 ]; then
    for name in $(query "SELECT datname FROM pg_database WHERE datname ~ '$copies'"); do
        query "DROP DATABASE \"$name\""
    done
fi
"#;

/// Starts a process that cleans up once the test run `run` has ended. It is in its own group, so
/// that stopping the run with Ctrl-C does not stop it too.
pub fn clean_up_after(server: &str, copies: &str, run: u32) -> std::io::Result<Child> {
    Command::new("sh")
        .args(["-c", JANITOR, "janitor", server, copies, &run.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
}

/// The numbered copies the framework makes of the test database, one for each test that runs at a
/// time. It keeps them between runs; a test run here does not. The database itself is the developer's.
fn copies_of(url: &str) -> Option<String> {
    let name = url.split(['?', '#']).next()?.rsplit('/').next()?;

    (!name.is_empty()).then(|| format!("^{name}_(unit_)?[0-9]+$"))
}

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    // Each application names its own tenant databases, so parallel tests never share one.
    let prefix = tenant_prefix(std::process::id());
    let backups = std::env::temp_dir().join(&prefix).display().to_string();
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("APP_NAME", "Acme Suite"),
            // `.env` has already expanded `${APP_NAME}` into this one with its own value...
            ("MAIL_FROM_NAME", "Acme Suite"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("FEATURE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("MFA_REQUIRED_FOR_ADMINS", "false"),
            ("MAIL_MAILER", "log"),
            ("OTEL_SDK_DISABLED", "true"),
            ("QUEUE_CONNECTION", "sync"),
            ("SEARCH_ENGINE", "database"),
            ("SESSION_DRIVER", "memory"),
            ("SMS_SENDER", "log"),
            ("WORKFLOW_STORE", "memory"),
        ])
        // A developer's own provider credentials must not change what the tests see.
        .with_envs(
            [
                "GOOGLE_CLIENT_ID",
                "APPLE_CLIENT_ID",
                "FACEBOOK_CLIENT_ID",
                "INSTAGRAM_CLIENT_ID",
                "TIKTOK_CLIENT_ID",
            ]
            .map(|name| (name, "")),
        )
        .with_envs([
            ("BILLING_PAYMENTS_ENABLED", "false"),
            ("MIDTRANS_IS_PRODUCTION", "false"),
            ("PANDA_SALES_OPEN", "false"),
        ])
        .with_envs(
            [
                "PANDA_SELLER_NAME",
                "PANDA_SELLER_ADDRESS",
                "PANDA_SELLER_EMAIL",
                "PANDA_SELLER_PHONE",
            ]
            .map(|name| (name, "")),
        )
        .with_envs(["MIDTRANS_SERVER_KEY", "MIDTRANS_MERCHANT"].map(|name| (name, "")))
        .with_env("TENANCY_PREFIX", prefix.clone())
        .with_env("TENANCY_BACKUP_PATH", backups.clone())
        .with_env("TENANCY_SHARED_PASSWORD", SHARED_PASSWORD)
        .with_config({
            let prefix = prefix.clone();
            move |config, _| {
                let settings = config.section_mut::<Tenancy>();
                let server = settings.admin_url.clone().or_else(|| settings.database_url.clone());
                let url = |mode| server.as_deref().and_then(|url| support_url(url, &prefix, mode));
                settings.support_ro_url = url("ro");
                settings.support_pii_url = url("pii");
                // Writing opens in a later phase; the tests need the login to show it does nothing.
                settings.support_rw_url = url("rw");
            }
        })
        .with_services(move |app| {
            let settings = app.config().section::<Tenancy>();
            let url = settings.admin_url.clone().or_else(|| settings.database_url.clone());

            static FIRST: Once = Once::new();
            FIRST.call_once(|| {
                let database = settings.database_url.as_deref().and_then(copies_of);
                if let (Some(server), Some(copies)) = (&url, database)
                    && let Err(error) = clean_up_after(server, &copies, std::process::id())
                {
                    eprintln!("the test databases will stay behind: {error}");
                }
            });
            app.instance(TenantDatabases { url, prefix, backups });
            // The applications' own tables are theirs to test; these stand in for them.
            app.instance(
                TenantMigrations::bundled()
                    .with("hrms", db::migrations!("tests/fixtures/apps/HRMS/database/tenant"))
                    .with("fatms", db::migrations!("tests/fixtures/apps/FATMS/database/tenant")),
            );
        })
        .refresh_database()
}

/// Drops the databases and roles a test created, once its application is gone.
struct TenantDatabases {
    url: Option<String>,
    prefix: String,
    backups: String,
}

impl Drop for TenantDatabases {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.backups);
        let Some(url) = &self.url else {
            return;
        };
        let psql = |statement: String| {
            Command::new("psql")
                .args([url.as_str(), "-Atqc", &statement])
                .output()
                .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
                .unwrap_or_default()
        };
        let prefix = &self.prefix;

        for database in psql(format!(
            "SELECT datname FROM pg_database WHERE starts_with(datname, '{prefix}_')"
        ))
        .lines()
        {
            psql(format!(r#"DROP DATABASE "{database}" WITH (FORCE)"#));
        }

        for role in psql(format!(
            "SELECT rolname FROM pg_roles WHERE starts_with(rolname, '{prefix}_')"
        ))
        .lines()
        {
            psql(format!(r#"DROP ROLE "{role}""#));
        }
    }
}
