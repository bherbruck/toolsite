//! Where platform state lives: files under `DATA_DIR`, or Postgres when
//! `DATABASE_URL` is set.
//!
//! The bottom layer, beside `config`: `runtime` and `accounts` reach their
//! stores through here, so nothing in this module reaches up into HTTP,
//! `platform` or `Config`. It decides the backend once, at boot, and refuses
//! to start when the choice would split a site's state in two.

pub mod events;
pub mod leases;
pub mod pg;
pub mod rate;
pub mod rows;
pub mod runners;
pub mod bus;
pub mod placement;
pub mod tickets;

use std::{
    future::Future,
    path::Path,
    sync::{Arc, OnceLock},
};

/// Under `.site/`: this data directory's platform state belongs to Postgres
/// now. Written by the migration command, or by the first Postgres boot on a
/// directory that had nothing to migrate.
pub const MARKER: &str = "migrated-to-postgres";

/// The row in `platform.site_flags` that `toolsite migrate-to-postgres`
/// keeps on the database it copies into: `copying` from before its first
/// write until both sides compare equal, then `done`. A runner refuses to
/// start while it says anything but `done`, from any directory: until then
/// the database holds part of a site, an account without its two-step
/// secret or a grant without the marker that says it was adopted.
pub const TRANSFER_FLAG: &str = "migrated-from-files";

/// A `TRANSFER_FLAG` value.
pub fn transfer_flag(done: bool, at: u64) -> String {
    serde_json::json!({ "state": if done { "done" } else { "copying" }, "at": at }).to_string()
}

/// Whether a `TRANSFER_FLAG` value says the copy finished. Anything else,
/// one that cannot be read included, says it did not.
pub fn transfer_finished(value: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(value).is_ok_and(|value| value["state"] == "done")
}

/// The backend a site's platform state lives in, chosen once in `main`.
#[derive(Clone, Default)]
pub enum Backend {
    /// Today's storage, everything under `DATA_DIR`.
    #[default]
    Files,
    Postgres(Arc<pg::Postgres>),
}

/// The store handles every layer reaches platform state through. Each
/// store joins as it moves behind its trait, a handle chosen here from the
/// backend.
#[derive(Clone, Default)]
pub struct Stores {
    pub backend: Backend,
    pub role: placement::Role,
    pub bus_key: Option<[u8; 32]>,
    pub cluster: Option<Arc<placement::Cluster>>,
    /// This process in the runner registry, when it serves on Postgres.
    pub runner: Option<Arc<runners::Runner>>,
    /// Upload URLs, settings links, inline uploads, browser uploads,
    /// provider sign-ins, previews and handoff codes.
    pub tickets: tickets::Tickets,
    /// Names held by one holder at a time: a job's running slot.
    pub leases: leases::Leases,
    /// Counts under a key in a sliding window: an app's job starts.
    pub rates: rate::RateWindows,
}

impl Stores {
    /// The stores for a backend. On Postgres the ticket key comes from
    /// `TOOLSITE_SECRET_KEY`, as the boot guard already insists, so every
    /// runner opens what any runner sealed.
    pub fn new(backend: Backend, runner: Option<Arc<runners::Runner>>, secret_key: Option<&str>) -> Result<Stores, String> {
        let (tickets, leases, rates) = match &backend {
            Backend::Files => (tickets::Tickets::memory(), leases::Leases::memory(), rate::RateWindows::memory()),
            Backend::Postgres(postgres) => {
                let key = secret_key.ok_or("TOOLSITE_SECRET_KEY is required on Postgres")?;
                // Leases are held in the runner's name, so a row says which
                // process has a job; without a registry entry (a command, a
                // test) a name of its own does.
                let holder = runner.as_ref().map_or_else(|| crate::content::slug::random_token(12), |runner| runner.id.clone());
                (
                    tickets::Tickets::postgres(postgres.pool.clone(), &crate::seal::parse_key(key)?),
                    leases::Leases::postgres(postgres.pool.clone(), &holder),
                    rate::RateWindows::postgres(postgres.pool.clone()),
                )
            }
        };
        use placement::{Cluster, Role};
        let role = runner.as_deref().map(Role::from_runner).unwrap_or_default();
        let cluster = if matches!(role, Role::Control | Role::ControlEdge | Role::Edge | Role::Worker) {
            Some(Arc::new(Cluster::new(&strong_key(secret_key.ok_or("worker pools require TOOLSITE_SECRET_KEY")?)?)))
        } else {
            None
        };
        let bus_key = secret_key.filter(|_| matches!(backend, Backend::Postgres(_)))
            .map(crate::seal::parse_key).transpose()?.map(|key| crate::seal::derive(&key, "toolsite runner bus v1"));
        Ok(Stores { backend, role, cluster, bus_key, runner, tickets, leases, rates })
    }

    pub fn is_postgres(&self) -> bool {
        matches!(self.backend, Backend::Postgres(_))
    }

    /// Why an app's SQLite database may not be opened now, if it may not.
    /// App databases are files on one volume until they move to Postgres,
    /// and two runners writing one SQLite file over a shared volume is a
    /// split brain; a loud refusal beats a quiet corruption.
    pub fn sqlite_refusal(&self) -> Option<String> {
        if self.role != placement::Role::All {
            return Some("SQLite requires a single persistent server. Use [database] engine = 'postgres' for this app".into());
        }
        let runner = self.runner.as_ref()?;
        let peers = runner.peers();
        (!peers.is_empty()).then(|| {
            format!(
                "another toolsite runner is live on this database ({}); app databases are \
                 SQLite files on one volume, so they are refused until this runner is alone",
                peers.join(", ")
            )
        })
    }
}

/// What the environment says about the backend. Read once in `main`, and
/// by the `toolsite user` commands, through the same function.
pub struct Settings {
    pub database_url: Option<String>,
    /// `TOOLSITE_SECRET_KEY` as it was given. Checked here, used by `seal`.
    pub secret_key: Option<String>,
    /// Whether a bucket is configured for apps' files.
    pub bucket: bool,
    /// Connections the pool may hold, from `TOOLSITE_DATABASE_POOL`.
    pub pool_size: usize,
}

impl Settings {
    pub fn from_env(read: impl Fn(&str) -> Option<String>, bucket: bool) -> Result<Settings, String> {
        let pool_size = match read("TOOLSITE_DATABASE_POOL") {
            Some(value) => value
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|size| *size > 0)
                .ok_or_else(|| format!("TOOLSITE_DATABASE_POOL must be a whole number above 0, not {value:?}"))?,
            None => pg::DEFAULT_POOL_SIZE,
        };
        Ok(Settings {
            // The unprefixed name is what a platform's database injects.
            database_url: read("TOOLSITE_DATABASE_URL").or_else(|| read("DATABASE_URL")),
            secret_key: read("TOOLSITE_SECRET_KEY"),
            bucket,
            pool_size,
        })
    }
}

/// The boot guards. Each refusal says what to do next and never repeats a
/// secret: the caller logs it as it is.
///
/// On Postgres every runner must open every sealed value, so the key comes
/// from the environment and never from a file one runner made; apps' files
/// must be in a bucket, since a volume-local store is one runner's; and a
/// directory still holding file-mode state has to be migrated first, or the
/// site would come up empty beside its own data.
///
/// In file mode, a directory that moved to Postgres is refused, so nobody
/// writes to the old files after cutover by accident.
pub fn check(settings: &Settings, data_dir: &Path) -> Result<(), String> {
    let site = data_dir.join(".site");
    let migrated = site.join(MARKER).exists();
    if settings.database_url.is_none() {
        if migrated {
            return Err(format!(
                "this data directory moved to Postgres (.site/{MARKER} is present): set DATABASE_URL \
                 to serve it, or run `toolsite export-to-files` to bring its state back to files"
            ));
        }
        return Ok(());
    }

    let Some(key) = &settings.secret_key else {
        return Err("DATABASE_URL is set but TOOLSITE_SECRET_KEY is not: on Postgres every runner \
                    must open the same sealed values, so the key comes from the environment. Set it \
                    to 32 random bytes in base64 (`openssl rand -base64 32`)"
            .into());
    };
    strong_key(key)?;
    if !settings.bucket {
        return Err("DATABASE_URL is set but no bucket is: on Postgres apps' files must be shared \
                    between runners, so set TOOLSITE_BLOB_S3_ENDPOINT and TOOLSITE_BLOB_S3_BUCKET"
            .into());
    }
    if !migrated && site.join("auth.db").exists() {
        return Err(format!(
            "DATABASE_URL is set but this data directory still holds file-mode state (.site/auth.db) \
             and no .site/{MARKER}: run `toolsite migrate-to-postgres` with the server stopped, \
             or unset DATABASE_URL to keep serving from files"
        ));
    }
    Ok(())
}

/// `TOOLSITE_SECRET_KEY` as bytes, refused when it was plainly not made at
/// random. 32 random bytes take about 30 distinct values; a key typed by
/// hand, copied from an example or left as zeros takes a handful. On
/// Postgres this one key opens every sealed value and every ticket on every
/// runner, so a guessable one is refused rather than used.
pub fn strong_key(key: &str) -> Result<[u8; 32], String> {
    let bytes = crate::seal::parse_key(key)?;
    let distinct = bytes.iter().collect::<std::collections::HashSet<_>>().len();
    if distinct < 16 {
        return Err(format!(
            "TOOLSITE_SECRET_KEY has only {distinct} distinct bytes in 32, so it was not generated at random: \
             set it to `openssl rand -base64 32`"
        ));
    }
    Ok(bytes)
}

/// Chooses the backend: the guards, then for Postgres the pool and every
/// ladder. Logs what it chose, the database by host, port and name only.
pub async fn open(settings: &Settings, data_dir: &Path) -> Result<Backend, String> {
    check(settings, data_dir)?;
    let Some(url) = &settings.database_url else {
        tracing::info!(backend = "files", data_dir = %data_dir.display(), "platform state");
        return Ok(Backend::Files);
    };
    let postgres = pg::connect(url, settings.pool_size).await?;
    let applied = pg::migrate(&postgres.pool, pg::LADDERS).await?;
    if let Some(value) = pg::site_flag(&postgres.pool, TRANSFER_FLAG).await?
        && !transfer_finished(&value)
    {
        return Err(format!(
            "toolsite migrate-to-postgres has not finished copying into this database (platform.site_flags \
             {TRANSFER_FLAG}): run it again with the server stopped until both sides match"
        ));
    }
    claim(data_dir)?;
    tracing::info!(
        backend = "postgres",
        database = %postgres.target,
        tls = postgres.tls,
        pool = settings.pool_size,
        applied = ?applied,
        "platform state"
    );
    Ok(Backend::Postgres(Arc::new(postgres)))
}

/// Marks a directory that had nothing to migrate as Postgres's. Accounts
/// no longer write `.site/auth.db` here, but file mode must still refuse the
/// directory: started on it, it would come up with no accounts beside a
/// site whose accounts live in Postgres, and write an `auth.db` the next
/// Postgres boot would take for unmigrated state. Never replaces a marker
/// the migration command wrote.
fn claim(data_dir: &Path) -> Result<(), String> {
    let site = data_dir.join(".site");
    std::fs::create_dir_all(&site).map_err(|e| format!("could not create .site: {e}"))?;
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let body = serde_json::json!({ "at": at, "from": "an empty data directory: nothing to migrate" });
    match std::fs::OpenOptions::new().write(true).create_new(true).open(site.join(MARKER)) {
        Ok(mut file) => {
            use std::io::Write;
            file.write_all(format!("{body}\n").as_bytes())
                .map_err(|e| format!("could not write .site/{MARKER}: {e}"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(format!("could not write .site/{MARKER}: {e}")),
    }
}

static RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();

/// Keeps the server's runtime for `wait` on threads that did not come from
/// it. Called once from `main`.
pub fn keep_runtime(handle: tokio::runtime::Handle) {
    let _ = RUNTIME.set(handle);
}

/// Runs an async store call to completion from synchronous code: a wasm
/// host function or an account function, both already on a blocking thread.
///
/// Blocking an async worker thread would stall every task queued behind it,
/// so that is a panic, with a message naming the mistake, rather than a
/// slowdown nobody can trace.
pub fn wait<F: Future>(future: F) -> F::Output {
    let handle = tokio::runtime::Handle::try_current()
        .ok()
        .or_else(|| RUNTIME.get().cloned())
        .expect("state::wait needs a tokio runtime: none is entered here and none was kept");
    // tokio refuses to block a thread that drives tasks. Asking it with a
    // future that is already done finds out before the real call starts, so
    // the panic below can say what went wrong instead of tokio's general one.
    let probe = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle.block_on(async {})));
    if probe.is_err() {
        panic!(
            "state::wait was called on an async worker thread: a store call blocks its thread, \
             so call it from spawn_blocking or await the store directly"
        );
    }
    handle.block_on(future)
}

/// `wait` for the few synchronous callers that may also run on an async
/// worker: on one of a multi-threaded runtime's workers the thread is
/// handed over to blocking first (`block_in_place`), so the tasks queued
/// behind it move to another worker instead of stalling. On a blocking
/// thread it is `wait`. A single-threaded runtime's own thread has no other
/// worker to hand its tasks to, so there it panics, as `wait` does. The
/// catalog's blocking reads use this, since host labels are read
/// synchronously while a request is routed.
pub fn wait_in_place<F: Future>(future: F) -> F::Output {
    let handle = tokio::runtime::Handle::try_current()
        .ok()
        .or_else(|| RUNTIME.get().cloned())
        .expect("state::wait_in_place needs a tokio runtime: none is entered here and none was kept");
    // No probe here, unlike `wait`: this is the expected path, and a caught
    // panic still reaches the panic hook and the log.
    tokio::task::block_in_place(|| handle.block_on(future))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

    fn postgres(key: Option<&str>, bucket: bool) -> Settings {
        Settings {
            database_url: Some("postgres://toolsite:hunter2@db.internal:5432/site".into()),
            secret_key: key.map(str::to_string),
            bucket,
            pool_size: 4,
        }
    }

    fn files() -> Settings {
        Settings { database_url: None, secret_key: None, bucket: false, pool_size: 4 }
    }

    fn touch(dir: &Path, name: &str) {
        std::fs::create_dir_all(dir.join(".site")).unwrap();
        std::fs::write(dir.join(".site").join(name), b"x").unwrap();
    }

    #[test]
    fn file_mode_starts_on_an_empty_or_a_file_mode_directory() {
        let dir = tempfile::tempdir().unwrap();
        check(&files(), dir.path()).unwrap();
        touch(dir.path(), "auth.db");
        check(&files(), dir.path()).unwrap();
    }

    #[test]
    fn file_mode_refuses_a_directory_that_moved_to_postgres() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), MARKER);
        let why = check(&files(), dir.path()).unwrap_err();
        assert!(why.contains("DATABASE_URL") && why.contains("toolsite export-to-files"), "{why}");
    }

    #[test]
    fn postgres_mode_refuses_to_start_without_the_secret_key() {
        let dir = tempfile::tempdir().unwrap();
        let why = check(&postgres(None, true), dir.path()).unwrap_err();
        assert!(why.contains("TOOLSITE_SECRET_KEY"), "{why}");
        assert!(!why.contains("hunter2"), "the refusal repeated the database password: {why}");
    }

    #[test]
    fn postgres_mode_refuses_a_secret_key_that_is_not_32_bytes_without_repeating_it() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["not base64 at all!", "c2hvcnQ=", "s3cr3t-value-that-should-not-be-logged"] {
            let why = check(&postgres(Some(bad), true), dir.path()).unwrap_err();
            assert!(why.contains("TOOLSITE_SECRET_KEY"), "{why}");
            assert!(!why.contains(bad), "the refusal repeated the key: {why}");
        }
    }

    #[test]
    fn postgres_mode_refuses_a_secret_key_that_was_not_made_at_random_without_repeating_it() {
        let dir = tempfile::tempdir().unwrap();
        let zeros = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
        let typed = data_encoding::BASE64.encode(b"passwordpasswordpasswordpassword");
        for weak in [zeros, typed.as_str()] {
            let why = check(&postgres(Some(weak), true), dir.path()).unwrap_err();
            assert!(why.contains("TOOLSITE_SECRET_KEY") && why.contains("openssl rand"), "{why}");
            assert!(!why.contains(weak), "the refusal repeated the key: {why}");
        }
        check(&postgres(Some(KEY), true), dir.path()).unwrap();
    }

    #[test]
    fn postgres_mode_refuses_to_start_without_a_bucket() {
        let dir = tempfile::tempdir().unwrap();
        let why = check(&postgres(Some(KEY), false), dir.path()).unwrap_err();
        assert!(why.contains("TOOLSITE_BLOB_S3_BUCKET"), "{why}");
        assert!(!why.contains(KEY), "{why}");
    }

    #[test]
    fn postgres_mode_refuses_file_mode_state_that_was_not_migrated() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "auth.db");
        let why = check(&postgres(Some(KEY), true), dir.path()).unwrap_err();
        assert!(why.contains("toolsite migrate-to-postgres"), "{why}");
    }

    #[test]
    fn postgres_mode_starts_on_an_empty_or_a_migrated_directory() {
        let dir = tempfile::tempdir().unwrap();
        check(&postgres(Some(KEY), true), dir.path()).unwrap();
        touch(dir.path(), "auth.db");
        touch(dir.path(), MARKER);
        check(&postgres(Some(KEY), true), dir.path()).unwrap();
    }

    #[test]
    fn a_claim_never_replaces_the_marker_the_migration_wrote() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".site")).unwrap();
        std::fs::write(dir.path().join(".site").join(MARKER), b"migrated: 12 accounts").unwrap();
        claim(dir.path()).unwrap();
        assert_eq!(std::fs::read(dir.path().join(".site").join(MARKER)).unwrap(), b"migrated: 12 accounts");

        let fresh = tempfile::tempdir().unwrap();
        claim(fresh.path()).unwrap();
        // The directory is Postgres's now: file mode refuses it.
        assert!(check(&files(), fresh.path()).is_err());
    }

    #[test]
    fn the_pool_size_must_be_a_positive_number() {
        let read = |value: &'static str| move |name: &str| (name == "TOOLSITE_DATABASE_POOL").then(|| value.to_string());
        assert_eq!(Settings::from_env(read("4"), false).unwrap().pool_size, 4);
        assert!(Settings::from_env(read("0"), false).is_err());
        assert!(Settings::from_env(read("many"), false).is_err());
        assert_eq!(Settings::from_env(|_| None, false).unwrap().pool_size, pg::DEFAULT_POOL_SIZE);
    }

    #[test]
    #[should_panic(expected = "async worker thread")]
    fn wait_panics_on_an_async_worker_thread() {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).build().unwrap();
        runtime.block_on(async {
            tokio::spawn(async { wait(async { 1 }) }).await.map_err(|e| std::panic::resume_unwind(e.into_panic())).unwrap()
        });
    }

    async fn slow_answer() -> u32 {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        42
    }

    /// Every place a blocking catalog read happens: an async worker of the
    /// server's runtime, a blocking thread of either kind of runtime.
    #[test]
    fn wait_in_place_answers_on_a_worker_and_on_a_blocking_thread() {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let on_worker = runtime.block_on(async { tokio::spawn(async { wait_in_place(slow_answer()) }).await.unwrap() });
        assert_eq!(on_worker, 42);
        let on_blocking = runtime.block_on(async { tokio::task::spawn_blocking(|| wait_in_place(slow_answer())).await.unwrap() });
        assert_eq!(on_blocking, 42);

        let single = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let on_blocking = single.block_on(async { tokio::task::spawn_blocking(|| wait_in_place(slow_answer())).await.unwrap() });
        assert_eq!(on_blocking, 42);
    }

    #[test]
    #[should_panic]
    fn wait_in_place_panics_on_a_single_threaded_runtimes_own_thread() {
        let single = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        single.block_on(async { wait_in_place(slow_answer()) });
    }

    #[tokio::test]
    async fn wait_runs_a_store_call_on_a_blocking_thread() {
        let got = tokio::task::spawn_blocking(|| {
            wait(async {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                41 + 1
            })
        })
        .await
        .unwrap();
        assert_eq!(got, 42);
    }
}
