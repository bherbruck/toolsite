// Toolsite is licensed under AGPL-3.0-only with the additional permission
// in APPLICATION-EXCEPTION.md at the repository root.

mod security;

use std::{net::SocketAddr, path::PathBuf, sync::Arc};
use tokio::fs;
use rmcp::ServiceExt;
use toolsite::{
    build_router,
    config::Config,
    platform::mcp::PageHost,
    platform::workers::{Role, validate_pool},
    runtime::wasm::Runtime,
    state::runners::{Runner, DEFAULT_INTERNAL_PORT, DEFAULT_POOL, worker_ip},
};

/// Run with no subcommand to serve. The subcommands exist for a shell on the
/// machine itself: they work directly on DATA_DIR, so bootstrapping the first
/// account needs no token and no network.
#[derive(clap::Parser)]
#[command(name = "toolsite", version)]
struct Cli {
    /// Speak MCP on stdin/stdout instead of waiting for HTTP.
    #[arg(long)]
    stdio: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Check deployment security settings without opening a database or starting the server.
    CheckSecurity,
    /// Accounts, straight against this machine's data directory.
    User {
        #[command(subcommand)]
        command: UserCommand,
    },
    /// Copies this data directory's platform state to DATABASE_URL and its
    /// files to the bucket, then compares both sides, with the server
    /// stopped. Safe to run again: it writes only what still differs.
    MigrateToPostgres {
        /// Compare both sides and write nothing.
        #[arg(long)]
        verify_only: bool,
    },
    /// Copies a Postgres site's state back into a data directory, for
    /// rolling back, with the server stopped.
    ExportToFiles {
        /// Compare both sides and write nothing.
        #[arg(long)]
        verify_only: bool,
        /// Write into this directory rather than the data directory; apps'
        /// databases are copied there from the data directory.
        #[arg(long)]
        to: Option<PathBuf>,
    },
    /// The key this site seals values with.
    Key {
        #[command(subcommand)]
        command: KeyCommand,
    },
}

#[derive(clap::Subcommand)]
enum KeyCommand {
    /// Prints `.site/secret.key` as base64, for TOOLSITE_SECRET_KEY.
    Show,
}

#[derive(clap::Subcommand)]
enum UserCommand {
    /// Create an account. Prints a one-time link for choosing a password
    /// unless one is given here.
    Add {
        email: String,
        #[arg(long)]
        admin: bool,
        /// Skip the link and set the password now. Ends up in shell history.
        #[arg(long)]
        password: Option<String>,
    },
    /// A fresh link for someone who lost theirs, or never set a password.
    Invite { email: String },
    /// Everyone, with their status.
    List,
    /// Stop an account signing in, and end its sessions now.
    Disable { email: String },
    /// Let a disabled account back in.
    Enable { email: String },
    /// Remove someone's two-step sign-in (lost phone and recovery codes),
    /// and end their sessions. The way back in for the only admin.
    ResetMfa { email: String },
}

/// The advertised endpoint and listener must agree before the process
/// opens any database or advertises itself to a gateway.
struct Server {
    role: Role,
    addr: SocketAddr,
    runner: Option<Arc<Runner>>,
}

/// UDP connect asks the OS for a route without sending any packets.
fn private_route(host: &str) -> Result<std::net::IpAddr,String> {
    use std::net::{UdpSocket,ToSocketAddrs};
    for target in (host, 5432).to_socket_addrs().map_err(|_|"could not resolve TOOLSITE_DISCOVERY_HOST")? {
        if worker_ip(&target.ip().to_string()).is_err() {continue}
        let Ok(socket)=UdpSocket::bind(if target.is_ipv4() {"0.0.0.0:0"} else {"[::]:0"}) else {continue};
        if socket.connect(target).is_ok() && let Ok(addr)=socket.local_addr()
            && let Ok(ip)=worker_ip(&addr.ip().to_string()) {return Ok(ip)}
    }
    Err("no private route to TOOLSITE_DISCOVERY_HOST. Set TOOLSITE_RUNNER_ADDRESS to this replica's private IP".into())
}

impl Server {
    fn read(
        read: &dyn Fn(&[&str]) -> Option<String>,
        stdio: bool,
        settings: &toolsite::state::Settings,
        data_dir: &std::path::Path,
    ) -> Result<Self, String> {
        let role = Role::parse(read(&["TOOLSITE_ROLE"]).as_deref().unwrap_or("all"))?;
        if matches!(role, Role::Worker | Role::Http | Role::Edge | Role::Control | Role::ControlEdge) {
            if stdio {
                return Err("this role does not serve MCP on stdio".into());
            }
            if role == Role::Http && read(&["TOOLSITE_PORTS"]).is_some() {
                return Err("HTTP mode cannot expose raw ports".into());
            }
        }
        if role != Role::All {
            if settings.database_url.is_none() || read(&["TOOLSITE_APPS_DATABASE_URL"]).is_none() {
                return Err("split and HTTP roles require DATABASE_URL and TOOLSITE_APPS_DATABASE_URL".into());
            }
            // Includes the shared key and bucket requirements. Also check the
            // bucket credentials here, so check-security catches omissions.
            toolsite::state::check(settings, data_dir)?;
            bucket_from_env(read)?;
        }

        let port_number = |name: &str| {
            read(&[name]).map(|s| {
                s.trim().parse::<u16>().ok().filter(|p| *p != 0)
                    .ok_or_else(|| format!("{name} must be a port number from 1 to 65535"))
            }).transpose()
        };
        let port = port_number("PORT")?;
        let internal = port_number("TOOLSITE_INTERNAL_PORT")?;
        let pool = read(&["TOOLSITE_POOL"]).unwrap_or_else(|| DEFAULT_POOL.into());
        validate_pool(pool.trim())?;
        let mut address = read(&["TOOLSITE_RUNNER_ADDRESS"]);
        let (addr, internal_port) = if matches!(role,Role::Worker|Role::Control) {
            let ip = match address.as_deref() {
                Some("fly") => worker_ip(&read(&["FLY_PRIVATE_IP"]).ok_or("fly requires FLY_PRIVATE_IP")?)?,
                Some("auto") => private_route(&read(&["TOOLSITE_DISCOVERY_HOST"]).ok_or("auto requires TOOLSITE_DISCOVERY_HOST")?)?,
                Some(value) => worker_ip(value)?,
                None => return Err("private roles require TOOLSITE_RUNNER_ADDRESS".into()),
            };
            address = Some(ip.to_string());
            let listen = port.or(internal).unwrap_or(DEFAULT_INTERNAL_PORT);
            if internal.is_some_and(|p| p != listen) {
                return Err("TOOLSITE_INTERNAL_PORT must equal PORT on private roles".into());
            }
            (SocketAddr::new(ip, listen), listen)
        } else {
            let ip = read(&["TOOLSITE_BIND_ADDRESS"]).as_deref().unwrap_or("0.0.0.0")
                .trim().parse().map_err(|_| "TOOLSITE_BIND_ADDRESS must be an IP address")?;
            (SocketAddr::new(ip, port.unwrap_or(8080)), internal.unwrap_or(DEFAULT_INTERNAL_PORT))
        };
        let runner = settings.database_url.as_ref().map(|_| {
            Arc::new(Runner::new(role.labels(), pool.trim(), address, internal_port))
        });
        Ok(Self { role, addr, runner })
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::var("TOOLSITE_ROLE").as_deref()==Ok("builder") {
        return toolsite::platform::builder::serve().await;
    }
    // Local dev convenience; in a container the env is set directly.
    dotenvy::dotenv().ok();

    let cli = <Cli as clap::Parser>::parse();

    // Speaking MCP over stdio makes stdout the protocol channel, so every log
    // line has to go to stderr or it corrupts the stream.
    let stdio = cli.stdio || std::env::var("MCP_STDIO").is_ok_and(|v| v != "0");

    // Without this the default filter drops everything, so a deployed instance
    // looks silent even while it's rejecting requests.
    let logs = tracing_subscriber::fmt().with_env_filter(
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
    );
    if stdio {
        logs.with_writer(std::io::stderr).init();
    } else {
        logs.init();
    }

    // Ours are prefixed so they cannot collide with anything else in a shared
    // environment; the first name is current and the rest are kept working.
    // PORT and RUST_LOG stay unprefixed on purpose — the platform injects the
    // one and the Rust ecosystem owns the other.
    let read = |names: &[&str]| {
        names
            .iter()
            .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
    };

    let data_dir = PathBuf::from(
        read(&["TOOLSITE_DATA_DIR", "DATA_DIR"]).unwrap_or_else(|| "/data".into()),
    );
    // Where platform state lives: files, or Postgres when DATABASE_URL is
    // set. Decided before anything touches .site/, so a refusal leaves the
    // directory as it found it, and shared with the user commands so they
    // work against the same backend the server does.
    let bucket = read(&["TOOLSITE_BLOB_S3_ENDPOINT", "ENDPOINT"]).is_some()
        && read(&["TOOLSITE_BLOB_S3_BUCKET", "BUCKET"]).is_some();
    let settings = toolsite::state::Settings::from_env(|name| read(&[name]), bucket).unwrap_or_else(|why| refuse(&why));

    let check = matches!(cli.command, Some(Command::CheckSecurity));
    let serving = if check || cli.command.is_none() {
        let security = security::Security::read(
            read, &data_dir, read(&["TOOLSITE_SECRET_KEY"]).as_deref(), stdio, check,
        ).unwrap_or_else(|why| refuse(&why));
        let server = Server::read(&read, stdio, &settings, &data_dir).unwrap_or_else(|why| refuse(&why));
        if check {
            eprintln!("Local security settings passed. DNS, TLS, stored data and identity provider policies were not tested.");
            return Ok(());
        }
        Some((security, server))
    } else {
        None
    };
    fs::create_dir_all(&data_dir).await?;
    toolsite::state::keep_runtime(tokio::runtime::Handle::current());

    // The commands that move a site between backends run before the boot
    // guards, which exist to stop a server on a half-moved site.
    match cli.command {
        Some(Command::MigrateToPostgres { verify_only }) => {
            let s3 = bucket_from_env(&read).unwrap_or_else(|why| refuse(&why));
            return migrate_to_postgres(data_dir, settings, s3, verify_only).await;
        }
        Some(Command::ExportToFiles { verify_only, to }) => {
            let s3 = bucket_from_env(&read).unwrap_or_else(|why| refuse(&why));
            return export_to_files(data_dir, to, settings, s3, verify_only).await;
        }
        Some(Command::Key { command: KeyCommand::Show }) => return show_key(&data_dir, settings.secret_key.as_deref()),
        _ => {}
    }

    let backend = toolsite::state::open(&settings, &data_dir).await.unwrap_or_else(|why| refuse(&why));

    if let Some(Command::User { command }) = cli.command {
        let stores = toolsite::state::Stores::new(backend, None, settings.secret_key.as_deref())
            .unwrap_or_else(|why| refuse(&why));
        let base_url = read(security::BASE_URL_VARS);
        // Account calls block their thread, and on Postgres they wait on
        // this runtime, which refuses to be waited on from its own worker.
        return tokio::task::spawn_blocking(move || run_user_command(command, data_dir, base_url, stores)).await?;
    }

    let (security, Server { role, addr, runner }) = serving.expect("server startup checked its settings");
    let security::Security { base_url, valid_tokens, default_gate, apps, mfa, providers, passwords } = security;
    let control = matches!(role, Role::All | Role::Control | Role::ControlEdge);
    let _builder = if read(&["TOOLSITE_ROLE"]).as_deref().is_some_and(|s| s.trim()=="all,builder") {
        Some(toolsite::platform::builder::start_local(&data_dir).await?)
    } else {
        if control { toolsite::platform::builder::configure()?; }
        None
    };

    // Ceilings, in megabytes. Zero lifts one entirely.
    let megabytes = |names: &[&str], default: u64| -> u64 {
        match read(names) {
            Some(value) => value
                .trim()
                .parse::<u64>()
                .unwrap_or_else(|_| panic!("{} must be a whole number of MB (0 for no limit), not {value:?}", names[0]))
                * 1024
                * 1024,
            None => default,
        }
    };
    let max_db_bytes = megabytes(&["TOOLSITE_MAX_DB_MB"], toolsite::config::DEFAULT_MAX_DB_BYTES);
    let max_blob_bytes = megabytes(&["TOOLSITE_MAX_BLOB_MB"], toolsite::config::DEFAULT_MAX_BLOB_BYTES);

    // Files go to a bucket when one is configured, else beside the app on
    // disk. The unprefixed names are what a Railway bucket injects by
    // reference, so pointing at one is five variable references and nothing
    // else.
    let blobs = match bucket_from_env(&read).unwrap_or_else(|why| panic!("{why}")) {
        Some(s3) => toolsite::runtime::blobs::Blobs {
            backend: toolsite::runtime::blobs::Backend::S3(s3),
            max_bytes: max_blob_bytes,
            max_write_bytes: max_blob_bytes,
        },
        None => toolsite::runtime::blobs::Blobs::local(max_blob_bytes),
    };
    // A file a handler or job writes in pieces is held to the blob ceiling
    // unless this says otherwise, in bytes: a job's export may need more
    // room than an upload should have.
    let blobs = match read(&["TOOLSITE_MAX_BLOB_WRITE_BYTES"]) {
        Some(value) => toolsite::runtime::blobs::Blobs {
            max_write_bytes: value.trim().parse::<u64>().unwrap_or_else(|_| {
                panic!("TOOLSITE_MAX_BLOB_WRITE_BYTES must be a whole number of bytes (0 for no limit), not {value:?}")
            }),
            ..blobs
        },
        None => blobs,
    };

    for provider in &providers {
        tracing::info!(
            provider = %provider.slug,
            name = %provider.name,
            kind = provider.kind_name(),
            allow_domain = provider.allow_domain.as_deref().unwrap_or("<none>"),
            "sign-in provider"
        );
    }

    tracing::info!(passwords = if passwords { "on" } else { "off" }, "password sign-in");

    // A GitHub App, when there is one, so apps can live in repositories and
    // deploy from them. The id and key are the App; the rest is optional.
    let github = match (
        read(&["TOOLSITE_GITHUB_APP_ID"]),
        read(&["TOOLSITE_GITHUB_APP_PRIVATE_KEY"]),
    ) {
        (Some(id), Some(key)) => Some(
            toolsite::platform::github::App::new(
                &id,
                &key,
                read(&["TOOLSITE_GITHUB_APP_SLUG"]),
                read(&["TOOLSITE_GITHUB_WEBHOOK_SECRET"]),
                read(&["TOOLSITE_GITHUB_API"]),
            )
            .unwrap_or_else(|why| panic!("{why}"))
            // Every app in a repository of its own unless the site says off.
            .mirroring(
                match read(&["TOOLSITE_GITHUB_MIRROR"]).as_deref().map(|v| v.trim().to_ascii_lowercase()).as_deref() {
                    None | Some("") | Some("on") => true,
                    Some("off") => false,
                    Some(other) => panic!("TOOLSITE_GITHUB_MIRROR must be on or off, not {other:?}"),
                },
                read(&["TOOLSITE_GITHUB_MIRROR_ACCOUNT"]),
            ),
        ),
        (None, None) => None,
        _ => panic!("set TOOLSITE_GITHUB_APP_ID and TOOLSITE_GITHUB_APP_PRIVATE_KEY together, or neither"),
    };
    if let Some(app) = &github {
        if base_url.is_none() {
            panic!("TOOLSITE_BASE_URL is required with TOOLSITE_GITHUB_*: the README toolsite writes into a repository names the site");
        }
        tracing::info!(app_id = %app.app_id, webhook = app.install_url().is_some(), mirror = app.mirror, mirror_account = app.mirror_account.as_deref().unwrap_or("<the one installation>"), "github app configured");
    }

    match &apps {
        Some(apps) => tracing::info!(domain = %apps.domain, example = %apps.origin("<app>"), "subdomain mode: each app on its own host"),
        None => tracing::info!("path mode: apps at /p/<app>/ on the main host; set TOOLSITE_APPS_DOMAIN to give each app its own origin"),
    }

    tracing::info!(
        required_for = mfa.policy.as_str(),
        for_providers = mfa.for_providers,
        "two-step sign-in policy"
    );

    let port = addr.port();

    // Screenshots: a sidecar named by TOOLSITE_BROWSER_URL, else a browser in
    // this container, else none. Chosen once, here, so a missing one is a
    // boot log line rather than a tool failure later.
    let renderer = toolsite::platform::screenshot::from_env().unwrap_or_else(|why| panic!("{why}"));
    let preview_base = toolsite::platform::screenshot::preview_base_from_env(&format!("http://127.0.0.1:{port}"))
        .unwrap_or_else(|why| panic!("{why}"));
    match &renderer {
        Some(renderer) => tracing::info!(renderer = %renderer.describe(), preview_base = %preview_base, "screenshots available"),
        None => tracing::info!("screenshots unavailable: set TOOLSITE_BROWSER_URL for a sidecar or TOOLSITE_BROWSER for a local browser"),
    }

    // Printed at boot so a misconfigured deploy is obvious from the logs
    // rather than only from a client's opaque "can't connect".
    tracing::info!(
        bearer_auth = !valid_tokens.is_empty(),
        oauth_auth = base_url.is_some(),
        base_url = base_url.as_deref().unwrap_or("<unset>"),
        default_access = %default_gate,
        "auth configuration"
    );
    tracing::info!(
        blobs = blobs.describe(),
        max_db_mb = max_db_bytes / 1024 / 1024,
        max_blob_mb = max_blob_bytes / 1024 / 1024,
        max_blob_write_mb = blobs.max_write_bytes / 1024 / 1024,
        "storage configuration (0 MB means no ceiling)"
    );

    // Live connections: how many sockets an app and a person may hold, and
    // how fast an app may send. Whole numbers; the defaults suit one box.
    let count = |name: &str, default: u64| -> u64 {
        match read(&[name]) {
            Some(value) => value
                .trim()
                .parse::<u64>()
                .unwrap_or_else(|_| panic!("{name} must be a whole number, not {value:?}")),
            None => default,
        }
    };
    let socket_defaults = toolsite::runtime::connections::Limits::default();
    let socket_limits = toolsite::runtime::connections::Limits {
        per_app: count("TOOLSITE_SOCKETS_PER_APP", socket_defaults.per_app as u64) as usize,
        per_person: count("TOOLSITE_SOCKETS_PER_PERSON", socket_defaults.per_person as u64) as usize,
        total: count("TOOLSITE_SOCKETS_TOTAL", socket_defaults.total as u64) as usize,
        rate_per_app: count("TOOLSITE_SOCKET_MESSAGES_PER_SECOND", socket_defaults.rate_per_app as u64) as u32,
        check_every: socket_defaults.check_every,
        raw_per_app: count("TOOLSITE_TCP_PER_APP", socket_defaults.raw_per_app as u64) as usize,
        per_ip: count("TOOLSITE_TCP_PER_IP", socket_defaults.per_ip as u64) as usize,
        tcp_idle: std::time::Duration::from_secs(count("TOOLSITE_TCP_IDLE_SECONDS", socket_defaults.tcp_idle.as_secs())),
        udp_idle: std::time::Duration::from_secs(count("TOOLSITE_UDP_IDLE_SECONDS", socket_defaults.udp_idle.as_secs())),
        udp_per_second: count("TOOLSITE_UDP_PER_SECOND", socket_defaults.udp_per_second as u64) as u32,
        udp_queued_bytes: count("TOOLSITE_UDP_QUEUED_BYTES", socket_defaults.udp_queued_bytes as u64) as usize,
        tcp_send_timeout: std::time::Duration::from_secs(count(
            "TOOLSITE_TCP_SEND_SECONDS",
            socket_defaults.tcp_send_timeout.as_secs(),
        )),
    };
    tracing::info!(
        per_app = socket_limits.per_app,
        per_person = socket_limits.per_person,
        total = socket_limits.total,
        rate_per_app = socket_limits.rate_per_app,
        tcp_per_app = socket_limits.raw_per_app,
        tcp_per_ip = socket_limits.per_ip,
        tcp_idle_seconds = socket_limits.tcp_idle.as_secs(),
        udp_idle_seconds = socket_limits.udp_idle.as_secs(),
        udp_per_second = socket_limits.udp_per_second,
        udp_queued_bytes = socket_limits.udp_queued_bytes,
        tcp_send_seconds = socket_limits.tcp_send_timeout.as_secs(),
        "live connections configuration"
    );

    // Resident apps: the memory one gets when its manifest does not say,
    // and the most one may ask for.
    let resident_defaults = toolsite::runtime::resident::Residents::default();
    let resident_max = count("TOOLSITE_RESIDENT_MAX_MB", resident_defaults.max_memory_mb);
    let resident_memory = count("TOOLSITE_RESIDENT_MEMORY_MB", resident_defaults.default_memory_mb);
    if resident_memory > resident_max {
        panic!("TOOLSITE_RESIDENT_MEMORY_MB is {resident_memory}, past TOOLSITE_RESIDENT_MAX_MB of {resident_max}");
    }
    let mut residents = toolsite::runtime::resident::Residents::new(resident_memory, resident_max);
    // And what all of them together may take: threads, memory, waiting events.
    residents.max_instances = if role == Role::Http {
        0
    } else {
        count("TOOLSITE_RESIDENT_MAX", residents.max_instances as u64) as usize
    };
    residents.total_memory_mb = count("TOOLSITE_RESIDENT_TOTAL_MB", residents.total_memory_mb);
    residents.queue_depth = count("TOOLSITE_RESIDENT_QUEUE", residents.queue_depth as u64).max(1) as usize;
    if resident_max > residents.total_memory_mb {
        panic!(
            "TOOLSITE_RESIDENT_MAX_MB is {resident_max}, past TOOLSITE_RESIDENT_TOTAL_MB of {}",
            residents.total_memory_mb
        );
    }
    tracing::info!(
        memory_mb = resident_memory,
        max_mb = resident_max,
        instances = residents.max_instances,
        total_mb = residents.total_memory_mb,
        queue = residents.queue_depth,
        "resident apps configuration"
    );

    // TCP and UDP ports beyond HTTP, each given to one app by the site's
    // owner: `1883=mqtt-broker,5514/udp=syslog`. A bad map is a startup
    // error, not a device that cannot connect.
    let port_map = toolsite::platform::ports::PortMap {
        mappings: toolsite::platform::ports::parse(&read(&["TOOLSITE_PORTS"]).unwrap_or_default())
            .unwrap_or_else(|why| panic!("{why}")),
        ..Default::default()
    };
    if let Some(clash) = port_map
        .mappings
        .iter()
        .find(|m| m.socket.protocol == toolsite::content::store::PortProtocol::Tcp && m.socket.port == port)
    {
        panic!("TOOLSITE_PORTS maps {} to {}, but that is PORT, where HTTP is served", clash.socket, clash.app);
    }

    // What an app's [limits] may ask for. Defaults in runtime::limits; a
    // fuel ceiling of `none` meters no fuel and leaves the clock alone.
    let limits = toolsite::runtime::limits::Ceilings::from_env(|name| read(&[name])).unwrap_or_else(|why| panic!("{why}"));
    let job_starts = count(
        "TOOLSITE_JOB_STARTS_PER_MINUTE",
        toolsite::platform::schedule::DEFAULT_STARTS_PER_MINUTE as u64,
    ) as usize;
    let jobs_running = count(
        "TOOLSITE_JOBS_RUNNING_PER_APP",
        toolsite::platform::schedule::DEFAULT_RUNNING_PER_APP as u64,
    ) as usize;
    let calls_per_app = count(
        "TOOLSITE_CALLS_PER_APP",
        toolsite::runtime::turns::Turns::default_per_app() as u64,
    ) as usize;
    tracing::info!(
        request_fuel = ?limits.request_fuel,
        request_seconds = limits.request_seconds,
        job_fuel = ?limits.job_fuel,
        job_seconds = limits.job_seconds,
        query_rows = limits.query_rows,
        memory_mb = limits.memory_mb,
        job_starts_per_minute = job_starts,
        jobs_running_per_app = jobs_running,
        calls_per_app,
        "app limit ceilings"
    );

    let app_postgres = if let Some(url) = read(&["TOOLSITE_APPS_DATABASE_URL"]) {
        let key = settings.secret_key.as_deref()
            .unwrap_or_else(|| refuse("TOOLSITE_APPS_DATABASE_URL requires TOOLSITE_SECRET_KEY"));
        toolsite::state::strong_key(key).unwrap_or_else(|why| refuse(&why));
        Some(Arc::new(toolsite::runtime::apppg::provision::Provisioner::new(&url, key)
            .await.unwrap_or_else(|why| refuse(&why))))
    } else {
        None
    };
    let config = Arc::new(Config {
        app_postgres,
        data_dir,
        base_url,
        local_base: format!("http://localhost:{port}"),
        valid_tokens,
        max_db_bytes,
        blobs,
        providers,
        passwords,
        default_gate,
        github,
        renderer,
        preview_base,
        connections: Arc::new(toolsite::runtime::connections::Hub::new(socket_limits)),
        ports: port_map,
        residents: Arc::new(residents),
        apps,
        mfa,
        limits,
        turns: Arc::new(toolsite::runtime::turns::Turns::new(calls_per_app)),
        jobs: Arc::new(toolsite::platform::schedule::Jobs::new(job_starts).with_running_per_app(jobs_running)),
        stores: toolsite::state::Stores::new(backend, runner, settings.secret_key.as_deref())
            .unwrap_or_else(|why| refuse(&why)),
    });

    toolsite::state::bus::start(&config).await.map_err(anyhow::Error::msg)?;
    let runtime = Runtime::new()?;
    let streams = toolsite::platform::streams::listen_worker(toolsite::AppState {
        config:config.clone(),runtime:runtime.clone(),
    },addr).await?;
    if role == Role::Edge {
        toolsite::platform::ports::listen(config.clone(),runtime.clone()).await.map_err(anyhow::Error::msg)?;
    }
    // Bind first, so a port conflict never publishes an unusable worker.
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let control_stop = tokio_util::sync::CancellationToken::new();
    if let (toolsite::state::Backend::Postgres(postgres), Some(runner)) = (&config.stores.backend, &config.stores.runner) {
        runner.register(&postgres.pool).await.unwrap_or_else(|why| refuse(&why));
        tracing::info!(
            runner = %runner.id,
            roles = %runner.roles.join(","),
            pool = %runner.pool,
            address = runner.address.as_deref().unwrap_or("<unset>"),
            internal_port = runner.internal_port,
            "registered as a runner"
        );
        let shutdown = runner.clone().until_shutdown(postgres.pool.clone());
        if !control {
            let app = build_router(config.clone(), runtime.clone());
            tracing::info!("listening on {addr}");
            // Stop advertising, then give requests admitted by Axum time
            // to finish. Keep the row during the drain for transfer guards.
            let stop=streams.stop_token();
            let cluster=config.stores.cluster.clone();
            let shutdown=async move {
                shutdown.await;
                if let Some(cluster)=cluster {cluster.drain();}
                stop.cancel();
            };
            let result = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(shutdown).await;
            streams.drain().await;
            toolsite::platform::workers::finish_drain(&config).await;
            runner.leave(&postgres.pool).await;
            result?;
            return Ok(());
        }
        // The combined process can have SQLite open. Keep its old shutdown
        // behavior: leave and exit together, including in stdio mode.
        let signal = control_stop.clone();
        let cluster = config.stores.cluster.clone();
        tokio::spawn(async move {
            shutdown.await;
            if let Some(cluster) = cluster {
                cluster.drain();
                signal.cancel();
            } else {
                std::process::exit(0);
            }
        });
    }

    // Only these roles own site maintenance and long-lived services.
    anyhow::ensure!(control, "the worker and http roles require a registered Postgres runner");

    // Per-app grants became View rows on their apps; done once.
    toolsite::platform::permissions::adopt_grants(&config).await;

    // A project move that stopped halfway, say with the process, is finished
    // before anything is served, so no request sees the state in between.
    if let Err(why) = toolsite::platform::projects::resume_pending(&config).await {
        tracing::error!(%why, "a project move could not be finished; it is tried again before the next move");
    }

    let app = build_router(config.clone(), runtime.clone());
    // One scheduler for the process, started here rather than with a
    // router: anything that builds a second router would fire every job twice.
    toolsite::platform::schedule::Scheduler::new(toolsite::AppState {
        config: config.clone(),
        runtime: runtime.clone(),
    })
    .spawn();

    // Apps made before the site kept every app in GitHub get their
    // repositories now, in the background, once the site is up.
    if toolsite::platform::github::mirrors_every_app(&config) {
        let config = config.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            toolsite::platform::github::name_made_repositories(&config).await;
            let (made, left) = toolsite::platform::github::mirror_every_app(&config).await;
            for (app, repo) in &made {
                tracing::info!(%app, %repo, "repository made for an existing app");
            }
            tracing::info!(made = made.len(), left = left.len(), "every app with source is mirrored");
        });
    }
    if role != Role::Control {
        toolsite::platform::ports::listen(config.clone(), runtime.clone())
            .await
            .unwrap_or_else(|why| panic!("a port in TOOLSITE_PORTS could not be opened: {why}"));
    }
    tracing::info!("listening on {addr}");

    if !stdio {
        axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(control_stop.cancelled_owned()).await?;
        streams.drain().await;
        if let (toolsite::state::Backend::Postgres(pg), Some(runner)) = (&config.stores.backend, &config.stores.runner) {
            runner.leave(&pg.pool).await;
        }
        return Ok(());
    }

    // The web server keeps running alongside: an agent talks MCP over stdio
    // but still needs somewhere to curl uploads to, and somewhere to view the
    // published page.
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            tracing::error!(%error, "web server stopped");
        }
    });

    tracing::info!("serving MCP on stdio");
    let service = PageHost::new(config, runtime)
        .serve(rmcp::transport::stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}

/// The bucket the environment names, if it names one.
fn bucket_from_env(read: &dyn Fn(&[&str]) -> Option<String>) -> Result<Option<toolsite::runtime::blobs::S3>, String> {
    match (read(&["TOOLSITE_BLOB_S3_ENDPOINT", "ENDPOINT"]), read(&["TOOLSITE_BLOB_S3_BUCKET", "BUCKET"])) {
        (Some(endpoint), Some(bucket)) => {
            let access_key_id = read(&["TOOLSITE_BLOB_S3_ACCESS_KEY_ID", "ACCESS_KEY_ID"])
                .ok_or("a blob bucket needs TOOLSITE_BLOB_S3_ACCESS_KEY_ID")?;
            let secret = read(&["TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY", "SECRET_ACCESS_KEY"])
                .ok_or("a blob bucket needs TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY")?;
            let region = read(&["TOOLSITE_BLOB_S3_REGION", "REGION"]).unwrap_or_else(|| "auto".into());
            let path_style = read(&["TOOLSITE_BLOB_S3_PATH_STYLE"]).is_some_and(|v| v != "0");
            toolsite::runtime::blobs::S3::new(&endpoint, &bucket, &region, &access_key_id, &secret, path_style).map(Some)
        }
        (None, None) => Ok(None),
        _ => Err("set TOOLSITE_BLOB_S3_ENDPOINT and TOOLSITE_BLOB_S3_BUCKET together, or neither".into()),
    }
}

/// What both transfer commands need: the database, with no server running
/// on it, and the bucket. With `writes` (a migration that copies), the
/// schema is brought current and the bucket must take a write; a run that
/// only reads writes to neither.
async fn transfer_target(
    settings: &toolsite::state::Settings,
    s3: Option<toolsite::runtime::blobs::S3>,
    writes: bool,
) -> Result<(Arc<toolsite::state::pg::Postgres>, toolsite::runtime::blobs::S3, String), String> {
    use toolsite::state::{pg, runners::Runner};
    let url = settings.database_url.as_deref().ok_or("set DATABASE_URL to the Postgres database the site moves to or from")?;
    let key = settings
        .secret_key
        .clone()
        .ok_or("set TOOLSITE_SECRET_KEY: on Postgres every sealed value opens with it (`toolsite key show` prints this site's)")?;
    toolsite::state::strong_key(&key)?;
    let s3 = s3.ok_or("set TOOLSITE_BLOB_S3_ENDPOINT and TOOLSITE_BLOB_S3_BUCKET: a Postgres site keeps its files in the bucket")?;
    let postgres = pg::connect(url, settings.pool_size).await?;
    if writes {
        pg::migrate(&postgres.pool, pg::LADDERS).await?;
    }
    let live = Runner::live(&postgres.pool)
        .await
        .map_err(|why| format!("{why} (has the database been migrated? run without --verify-only first)"))?;
    if !live.is_empty() {
        return Err(format!("a toolsite server is running on this database ({}): stop it first", live.join(", ")));
    }
    // A probe under .toolsite/tmp/, so a bucket that refuses writes is
    // found before anything is copied.
    if writes {
        let probe = format!(".toolsite/tmp/probe-{}", toolsite::content::slug::random_token(12));
        s3.object_put(&probe, "probe".into()).await.map_err(|why| format!("the bucket refused a write: {why}"))?;
        s3.object_delete(&probe).await?;
    }
    Ok((Arc::new(postgres), s3, key))
}

/// Prints a run's table and notes; an error when anything differs. `done`
/// is what a copy that finished says.
fn finish(report: toolsite::platform::transfer::Report, done: &str) -> anyhow::Result<()> {
    let done = if report.compared_only { "both sides match" } else { done };
    print!("{}", report.table());
    for note in &report.notes {
        println!("note: {note}");
    }
    println!("writes: {}", report.written);
    match report.differences() {
        0 => {
            println!("{done}");
            Ok(())
        }
        n => anyhow::bail!("{n} difference(s) between the two sides"),
    }
}

async fn migrate_to_postgres(
    data_dir: PathBuf,
    settings: toolsite::state::Settings,
    s3: Option<toolsite::runtime::blobs::S3>,
    verify_only: bool,
) -> anyhow::Result<()> {
    use toolsite::{platform::transfer, state::Backend};
    let options = transfer::Options { verify_only, ..Default::default() };
    let key = settings.secret_key.clone().ok_or_else(|| anyhow::anyhow!("set TOOLSITE_SECRET_KEY (`toolsite key show` prints this site's)"))?;
    let key_bytes = toolsite::seal::parse_key(&key).map_err(anyhow::Error::msg)?;
    // The files are read and the key checked before anything is written,
    // the schema included.
    let source = transfer::side(data_dir.clone(), Backend::Files, None, None).map_err(anyhow::Error::msg)?;
    let (prepared, source) = {
        let options = options.clone();
        tokio::task::spawn_blocking(move || transfer::prepare(&source, &key_bytes, &options).map(|prepared| (prepared, source)))
            .await?
            .map_err(anyhow::Error::msg)?
    };
    let (postgres, s3, key) = transfer_target(&settings, s3, !prepared.verify_only()).await.map_err(anyhow::Error::msg)?;
    let target = transfer::side(data_dir, Backend::Postgres(postgres), Some(s3), Some(&key)).map_err(anyhow::Error::msg)?;
    let report = tokio::task::spawn_blocking(move || transfer::migrate(prepared, &source, &target, &options))
        .await?
        .map_err(anyhow::Error::msg)?;
    finish(
        report,
        "migrated: start the server with DATABASE_URL set. Sessions and tokens carried over; file mode now refuses this directory",
    )
}

async fn export_to_files(
    data_dir: PathBuf,
    to: Option<PathBuf>,
    settings: toolsite::state::Settings,
    s3: Option<toolsite::runtime::blobs::S3>,
    verify_only: bool,
) -> anyhow::Result<()> {
    use toolsite::{platform::transfer, state::Backend};
    let (postgres, s3, key) = transfer_target(&settings, s3, false).await.map_err(anyhow::Error::msg)?;
    let target_dir = to.unwrap_or_else(|| data_dir.clone());
    fs::create_dir_all(&target_dir).await?;
    let source = transfer::side(data_dir, Backend::Postgres(postgres), Some(s3), Some(&key)).map_err(anyhow::Error::msg)?;
    let target = transfer::side(target_dir, Backend::Files, None, None).map_err(anyhow::Error::msg)?;
    let options = transfer::Options { verify_only, ..Default::default() };
    let report = tokio::task::spawn_blocking(move || transfer::export(&source, &target, &options))
        .await?
        .map_err(anyhow::Error::msg)?;
    finish(report, "exported: start the server without DATABASE_URL, keeping TOOLSITE_SECRET_KEY and the bucket settings")
}

/// Prints the key in `.site/secret.key`, for TOOLSITE_SECRET_KEY. Only on
/// this machine's terminal: it is never logged.
fn show_key(data_dir: &std::path::Path, configured: Option<&str>) -> anyhow::Result<()> {
    use base64::Engine as _;
    match toolsite::seal::file_key(data_dir).map_err(anyhow::Error::msg)? {
        Some(key) => {
            let text = base64::engine::general_purpose::STANDARD.encode(key);
            println!("{text}");
            match configured.map(toolsite::seal::parse_key) {
                Some(Ok(set)) if set != key => {
                    eprintln!("note: TOOLSITE_SECRET_KEY is set to another key; this site's values were sealed with the one above")
                }
                _ => {}
            }
            Ok(())
        }
        None if configured.is_some() => {
            eprintln!("this site has no .site/secret.key: it seals with TOOLSITE_SECRET_KEY, which is already set");
            Ok(())
        }
        None => anyhow::bail!("this site has no .site/secret.key yet: nothing has been sealed"),
    }
}

/// A boot refusal: logged at error, as the guard worded it (never with a
/// secret), and the process exits rather than serving a split site.
fn refuse(why: &str) -> ! {
    tracing::error!("refusing to start: {why}");
    std::process::exit(1);
}

/// Account management from a shell on the machine. No token, no HTTP — it
/// opens the account database the same way the server does.
fn run_user_command(
    command: UserCommand,
    data_dir: PathBuf,
    base_url: Option<String>,
    stores: toolsite::state::Stores,
) -> anyhow::Result<()> {
    use toolsite::accounts::users;

    let config = Config {
        app_postgres: None,
        data_dir,
        base_url: base_url.map(|url| {
            let url = url.trim().trim_matches('"').trim_end_matches('/').to_string();
            if url.contains("://") {
                url
            } else {
                format!("https://{url}")
            }
        }),
        local_base: "http://localhost:8080".to_string(),
        valid_tokens: Vec::new(),
        max_db_bytes: toolsite::config::DEFAULT_MAX_DB_BYTES,
        blobs: toolsite::runtime::blobs::Blobs::local(toolsite::config::DEFAULT_MAX_BLOB_BYTES),
        providers: Vec::new(),
        // The server's setting, so the shell cannot leave a password or a
        // setup link waiting for the day passwords come back on.
        passwords: !std::env::var("TOOLSITE_PASSWORDS").is_ok_and(|v| v.trim().eq_ignore_ascii_case("off")),
        default_gate: toolsite::config::DEFAULT_GATE.to_string(),
        github: None,
        renderer: None,
        preview_base: "http://127.0.0.1:8080".to_string(),
        connections: Arc::new(toolsite::runtime::connections::Hub::default()),
        ports: Default::default(),
        residents: Default::default(),
        apps: None,
        mfa: toolsite::accounts::mfa::Settings::off(),
        limits: Default::default(),
        turns: Default::default(),
        jobs: Default::default(),
        stores,
    };

    let report = |result: Result<(), String>, done: &str| -> anyhow::Result<()> {
        match result {
            Ok(()) => {
                println!("{done}");
                Ok(())
            }
            Err(message) => anyhow::bail!(message),
        }
    };

    match command {
        UserCommand::Add {
            email,
            admin,
            password: Some(password),
        } => {
            if !config.passwords {
                anyhow::bail!("TOOLSITE_PASSWORDS is off: leave out --password, and they sign in through the provider");
            }
            let user = users::sign_up_as(&config, &email, &password, admin)
                .map_err(anyhow::Error::msg)?;
            println!(
                "created {}{}",
                user.email,
                if user.is_admin { " as an admin" } else { "" }
            );
            Ok(())
        }
        UserCommand::Add {
            email,
            admin,
            password: None,
        } if !config.passwords => {
            let user = users::add_account(&config, &email, admin).map_err(anyhow::Error::msg)?;
            println!(
                "created {}{}; they sign in through the provider with this email",
                user.email,
                if user.is_admin { " as an admin" } else { "" }
            );
            Ok(())
        }
        UserCommand::Add {
            email,
            admin,
            password: None,
        } => {
            let (user, token) =
                users::invite(&config, &email, admin).map_err(anyhow::Error::msg)?;
            println!(
                "created {}{}\n\nOpen this to choose a password (48 hours, one use):\n{}",
                user.email,
                if user.is_admin { " as an admin" } else { "" },
                users::invite_url(&config, &token)
            );
            Ok(())
        }
        UserCommand::Invite { email } => {
            let token = users::reinvite(&config, &email).map_err(anyhow::Error::msg)?;
            println!("{}", users::invite_url(&config, &token));
            Ok(())
        }
        UserCommand::List => {
            let accounts = users::list_accounts(&config).map_err(anyhow::Error::msg)?;
            if accounts.is_empty() {
                println!("no accounts yet");
            }
            for account in accounts {
                println!(
                    "{:<36} {:<10} {:<12} {}{}",
                    account.email,
                    if account.is_active { "active" } else { "disabled" },
                    if account.mfa { "two-step on" } else { "two-step off" },
                    if account.is_admin { "admin " } else { "" },
                    account.created
                );
            }
            Ok(())
        }
        UserCommand::Disable { email } => report(
            users::set_active(&config, &email, false).and_then(|user_id| {
                toolsite::platform::oauth_store::revoke_for_user(&config, &user_id).map(drop)
            }),
            "disabled; its sessions and MCP client tokens are gone",
        ),
        UserCommand::Enable { email } => {
            report(users::set_active(&config, &email, true).map(drop), "active again")
        }
        UserCommand::ResetMfa { email } => {
            let (user_id, was_on) = toolsite::accounts::mfa::reset(&config, &email).map_err(anyhow::Error::msg)?;
            toolsite::platform::oauth_store::revoke_for_user(&config, &user_id).map_err(anyhow::Error::msg)?;
            println!(
                "{}; all sessions and MCP client tokens of {email} ended",
                if was_on { "two-step sign-in removed" } else { "two-step sign-in was off" }
            );
            Ok(())
        }
    }
}

#[cfg(test)]
mod server_tests {
    use super::*;

    fn read(role: &str, options: &[(&str, &str)], stdio: bool) -> Result<Server, String> {
        let mut env = std::collections::HashMap::from([
            ("TOOLSITE_ROLE", role),
            ("DATABASE_URL", "postgres://platform"),
            ("TOOLSITE_APPS_DATABASE_URL", "postgres://apps"),
            ("TOOLSITE_SECRET_KEY", "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="),
            ("TOOLSITE_BLOB_S3_ENDPOINT", "https://storage.example.org"),
            ("TOOLSITE_BLOB_S3_BUCKET", "site"),
            ("TOOLSITE_BLOB_S3_ACCESS_KEY_ID", "test"),
            ("TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY", "test"),
        ]);
        for &(key, value) in options {
            env.insert(key, value);
        }
        let read = |names: &[&str]| names.iter().find_map(|name| {
            env.get(name).filter(|value| !value.is_empty()).map(|value| value.to_string())
        });
        let settings = toolsite::state::Settings::from_env(|name| read(&[name]), read(&["TOOLSITE_BLOB_S3_BUCKET"]).is_some())?;
        let dir = tempfile::tempdir().unwrap();
        Server::read(&read, stdio, &settings, dir.path())
    }

    #[test]
    fn worker_binds_and_advertises_the_same_private_socket() {
        for (setting, expected) in [("PORT", 9191), ("TOOLSITE_INTERNAL_PORT", 9191), ("", 8081)] {
            let server = read("worker", &[
                ("TOOLSITE_RUNNER_ADDRESS", "fd00::1"), ("TOOLSITE_POOL", "reports"), (setting, "9191")
            ], false).unwrap();
            let runner = server.runner.unwrap();
            assert_eq!(server.addr, SocketAddr::new("fd00::1".parse().unwrap(), expected));
            assert_eq!(runner.internal_port, expected);
            assert_eq!(runner.address.as_deref(), Some("fd00::1"));
            assert_eq!(runner.roles, ["worker"]);
            assert_eq!(runner.pool, "reports");
        }
        assert!(read("worker", &[], false).is_err());
        assert_eq!(read("control",&[("TOOLSITE_RUNNER_ADDRESS","auto"),("TOOLSITE_DISCOVERY_HOST","127.0.0.1")],false).unwrap().addr.ip().to_string(),"127.0.0.1");
        assert!(private_route("192.0.2.1").is_err());
        assert!(read("worker", &[
            ("TOOLSITE_RUNNER_ADDRESS", "10.0.0.2"), ("PORT", "9000"), ("TOOLSITE_INTERNAL_PORT", "9001")
        ], false).is_err());
    }

    #[test]
    fn split_roles_require_shared_storage_and_reject_invalid_settings() {
        for role in ["worker", "control", "edge", "control,edge", "http"] {
            for key in ["DATABASE_URL", "TOOLSITE_APPS_DATABASE_URL", "TOOLSITE_SECRET_KEY",
                        "TOOLSITE_BLOB_S3_BUCKET", "TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY"] {
                assert!(read(role, &[("TOOLSITE_RUNNER_ADDRESS", "127.0.0.1"), (key, "")], false).is_err(), "{role} {key}");
            }
        }
        for role in ["worker", "http"] {
            assert!(read(role, &[("TOOLSITE_RUNNER_ADDRESS", "127.0.0.1")], true).is_err());
            assert_eq!(read(role, &[("TOOLSITE_RUNNER_ADDRESS", "127.0.0.1"), ("TOOLSITE_PORTS", "8089=test")], false).is_err(), role=="http");
        }
        assert!(read("worker", &[("TOOLSITE_RUNNER_ADDRESS", "10.0.0.2"), ("TOOLSITE_POOL", "bad pool")], false).is_err());
        assert!(read("unknown", &[], false).is_err());
    }

    #[test]
    fn default_combined_and_web_roles_keep_the_public_port() {
        for role in ["", "edge", "http"] {
            let server = read(role, &[("TOOLSITE_BIND_ADDRESS", "127.0.0.1")], false).unwrap();
            assert_eq!(server.addr, SocketAddr::from(([127, 0, 0, 1], 8080)));
            let runner = server.runner.unwrap();
            assert_eq!(runner.pool, DEFAULT_POOL);
            assert_eq!(runner.roles, if role.is_empty() { vec!["control", "worker"] } else { vec![role] });
        }
        let local = read("", &[("DATABASE_URL", "")], true).unwrap();
        assert!(local.runner.is_none());
        assert_eq!(local.role, Role::All);
    }
}
