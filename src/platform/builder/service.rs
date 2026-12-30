use super::{LOG_BYTES, TIMEOUT, archive, log_tail};
use crate::{
    content::slug::{random_token, valid_segment},
    platform::upload::MAX_UPLOAD_BYTES,
};
use anyhow::{Context, Result, bail, ensure};
use axum::{
    Router,
    body::{Bytes, to_bytes},
    extract::{Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{process::Child, sync::Semaphore};

fn forbidden(key: &str) -> bool {
    matches!(
        key,
        "DATABASE_URL"
            | "TOOLSITE_APPS_DATABASE_URL"
            | "TOOLSITE_SECRET_KEY"
            | "TOOLSITE_REDIS_URL"
            | "REDIS_URL"
            | "TOOLSITE_MCP_TOKEN"
            | "TOOLSITE_TOKEN"
            | "BEARER_TOKEN"
            | "MCP_TOKEN"
            | "TOOLSITE_MCP_OAUTH_CLIENT_SECRET"
            | "TOOLSITE_OAUTH_CLIENT_SECRET"
            | "OAUTH_CLIENT_SECRET"
            | "TOOLSITE_OAUTH_SECRET"
            | "ACCESS_KEY_ID"
            | "SECRET_ACCESS_KEY"
            | "AWS_ACCESS_KEY_ID"
            | "AWS_SECRET_ACCESS_KEY"
            | "AWS_SESSION_TOKEN"
    ) || key.starts_with("TOOLSITE_GITHUB_")
        || key.starts_with("TOOLSITE_LOGIN_")
        || key.starts_with("TOOLSITE_BLOB_S3_")
}

fn guard() -> Result<()> {
    for (name, value) in std::env::vars_os() {
        let key = name.to_string_lossy();
        ensure!(
            !forbidden(&key) || value.is_empty(),
            "builder refuses {key}. Remove platform credentials from its environment"
        );
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: geteuid has no arguments or side effects.
        ensure!(
            unsafe { libc::geteuid() } != 0,
            "builder must run as an unprivileged user"
        );
        super::sandbox::supported()?;
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    bail!("builder requires Linux")
}

#[derive(Clone)]
struct Server {
    token: Arc<str>,
    cache: Arc<PathBuf>,
    busy: Arc<Semaphore>,
}

fn router(server: Server) -> Router {
    Router::new()
        .route("/healthz", get(|| async { "ok\n" }))
        .route("/build", post(build))
        .with_state(server)
}

pub async fn serve() -> Result<()> {
    guard()?;
    let token = super::token()?;
    let local = std::env::var_os("TOOLSITE_BUILDER_LOCAL").is_some();
    let bind = if local { "127.0.0.1" } else { "0.0.0.0" };
    let port = if local {
        0
    } else {
        std::env::var("PORT")
            .unwrap_or_else(|_| "8082".into())
            .parse::<u16>()?
    };
    let listener = tokio::net::TcpListener::bind((bind, port)).await?;
    let cache = std::env::var_os("TOOLSITE_BUILDER_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("toolsite-builder-cache"));
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&cache)?;
        let meta = cache.symlink_metadata()?;
        // SAFETY: geteuid only returns the current effective user.
        ensure!(
            meta.is_dir() && meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0,
            "the builder user must own its private cache with mode 0700"
        );
    }
    let cache = fs::canonicalize(&cache)?;
    ensure!(
        !cache.starts_with("/usr") && !cache.starts_with("/lib"),
        "builder cache needs a private writable directory"
    );
    tempfile::tempfile_in(&cache).context("builder cache is not writable")?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    for tool in ["node", "npm", "pnpm", "yarn", "bun", "cargo"] {
        let found = std::env::split_paths(&path).any(|p| p.join(tool).is_file());
        eprintln!(
            "builder toolchain {tool}: {}",
            if found { "found" } else { "missing" }
        );
    }
    if local {
        println!("toolsite-builder-ready {}", listener.local_addr()?.port());
    }
    axum::serve(
        listener,
        router(Server {
            token: token.into(),
            cache: Arc::new(cache),
            busy: Arc::new(Semaphore::new(1)),
        }),
    )
    .await?;
    Ok(())
}

async fn build(State(server): State<Server>, request: Request) -> Response {
    let presented = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default();
    let diff = presented
        .bytes()
        .zip(server.token.bytes())
        .fold(0u8, |d, (a, b)| d | (a ^ b));
    if presented.len() != server.token.len() || diff != 0 {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(app) = request
        .headers()
        .get("x-toolsite-app")
        .and_then(|s| s.to_str().ok())
        .filter(|s| valid_segment(s) && s.len() <= 255)
        .map(str::to_owned)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Ok(permit) = server.busy.try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let Ok(Ok(body)) = tokio::time::timeout(
        Duration::from_secs(60),
        to_bytes(request.into_body(), MAX_UPLOAD_BYTES),
    )
    .await
    else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let cache = server.cache.join(app.as_str());
        compile(&app, body, &cache)
    })
    .await;
    match result {
        Ok(Ok(bytes)) => ([(header::CONTENT_TYPE, "application/gzip")], bytes).into_response(),
        Ok(Err(error)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            log_tail(&format!("{error:#}"), &server.token),
        )
            .into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[cfg(not(target_os = "linux"))]
fn compile(_: &str, _: Bytes, _: &Path) -> Result<Vec<u8>> {
    bail!("builder requires Linux")
}

#[cfg(target_os = "linux")]
fn compile(app: &str, body: Bytes, cache: &Path) -> Result<Vec<u8>> {
    let deadline = Instant::now() + TIMEOUT - Duration::from_secs(5);
    let source = archive::unpack(&body, true)?;
    let env = if let Some(raw) = source.get("toolsite.toml") {
        let manifest: crate::platform::manifest::Manifest =
            toml::from_str(std::str::from_utf8(raw)?)?;
        manifest.build.unwrap_or_default().env
    } else {
        Default::default()
    };
    for (k, v) in &env {
        ensure!(
            !k.is_empty()
                && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && !forbidden(k)
                && !k.starts_with("TOOLSITE_")
                && v.len() <= 4096
                && !v.contains('\0'),
            "invalid build.env setting"
        );
    }
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .prefix("toolsite-build-")
        .tempdir()?;
    let project = temp.path().join("project");
    fs::create_dir(temp.path().join("tmp"))?;
    for (path, data) in source {
        let file = project.join(path);
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(file, data)?;
    }
    seed(cache)?;
    let base = format!("/p/{app}/");
    let mut job = super::sandbox::Job {
        dir: temp.path(),
        cache,
        deadline,
        env: &env,
        log: String::new(),
    };
    let result = (|| -> Result<_> {
        toolsite_build::build_front_end(&project, &base, |cmd| job.run(cmd))?;
        let handler = toolsite_build::build_handler(&project, &base, |cmd| job.run(cmd))?;
        let root = toolsite_build::web_root(&project)?;
        let mut output = Output::default();
        if let Some(file) = handler {
            output.file(&project, &file, "handler.wasm".into())?;
        }
        output.walk(&root, &root, root == project, 0)?;
        Ok(output.files)
    })();
    let mut files = result.with_context(|| job.log.clone())?;
    files.insert("build.log".into(), log_tail(&job.log, "\0").into_bytes());
    let bytes = archive::pack(files)?;
    ensure!(bytes.len() <= MAX_UPLOAD_BYTES, "built archive too large");
    Ok(bytes)
}

#[cfg(target_os = "linux")]
fn seed(cache: &Path) -> Result<()> {
    if cache.exists() {
        ensure!(
            cache.symlink_metadata()?.is_dir(),
            "invalid cache directory"
        );
        return Ok(());
    }
    let parent = cache.parent().context("missing cache parent")?;
    let fresh = tempfile::tempdir_in(parent)?;
    let seed = Path::new("/opt/toolsite-seed");
    if seed.is_dir() {
        let status = std::process::Command::new("/bin/cp")
            .env_clear()
            .args(["-R", "--preserve=timestamps"])
            .arg(seed.join("."))
            .arg(fresh.path())
            .status()?;
        ensure!(status.success(), "could not seed dependency cache");
    }
    fs::rename(fresh.path(), cache)?;
    Ok(())
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct Output {
    files: archive::Files,
    size: u64,
    entries: usize,
}

#[cfg(target_os = "linux")]
impl Output {
    fn file(&mut self, root: &Path, file: &Path, name: String) -> Result<()> {
        use std::{
            ffi::CString,
            io::Read,
            os::{fd::FromRawFd, unix::ffi::OsStrExt},
        };
        file.strip_prefix(root)?;
        // Reject links in every component in the same syscall that opens the
        // file. A helper process may still be holding a writable descriptor.
        let name_on_disk = CString::new(file.as_os_str().as_bytes())?;
        let how = [
            (libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NONBLOCK) as u64,
            0,
            libc::RESOLVE_NO_SYMLINKS,
        ];
        // SAFETY: open_how v0 has three u64 fields. The returned descriptor
        // is owned on success and the path is NUL terminated.
        let handle = unsafe {
            let fd = libc::syscall(
                libc::SYS_openat2,
                libc::AT_FDCWD,
                name_on_disk.as_ptr(),
                &how,
                std::mem::size_of_val(&how),
            );
            if fd < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            fs::File::from_raw_fd(fd as i32)
        };
        let meta = handle.metadata()?;
        ensure!(meta.is_file(), "output must be regular files");
        self.size = self.size.saturating_add(meta.len());
        ensure!(
            self.size <= crate::content::bundle::MAX_BUNDLE_UNPACKED - LOG_BYTES as u64,
            "build output too large"
        );
        let mut bytes = Vec::new();
        handle.take(meta.len() + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 == meta.len(),
            "output changed during collection"
        );
        self.files.insert(name, bytes);
        Ok(())
    }
    fn walk(&mut self, root: &Path, dir: &Path, plain: bool, depth: usize) -> Result<()> {
        ensure!(
            depth < 62 && dir.symlink_metadata()?.is_dir(),
            "invalid output directory"
        );
        for entry in fs::read_dir(dir)? {
            self.entries += 1;
            ensure!(
                self.entries < crate::content::bundle::MAX_BUNDLE_ENTRIES - 1,
                "too many output files"
            );
            let entry = entry?;
            let path = entry.path();
            let name = path
                .strip_prefix(root)?
                .to_str()
                .context("file name must be UTF-8")?;
            if plain
                && matches!(
                    name,
                    "handler"
                        | "migrations"
                        | "handler.wasm"
                        | "toolsite.toml"
                        | "src"
                        | "README.md"
                        | "NOTES.md"
                )
            {
                continue;
            }
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if entry.file_type()?.is_dir() {
                self.walk(root, &path, plain, depth + 1)?;
            } else {
                ensure!(
                    crate::content::slug::valid_asset_path(name),
                    "unsupported asset name"
                );
                self.file(root, &path, format!("dist/{name}"))?;
            }
        }
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
pub async fn start_local(_: &Path) -> Result<Child> {
    bail!("local builder requires Linux")
}

#[cfg(target_os = "linux")]
pub async fn start_local(data_dir: &Path) -> Result<Child> {
    use std::os::unix::fs::MetadataExt;
    use tokio::io::{AsyncBufReadExt, BufReader};
    ensure!(
        std::env::var_os("TOOLSITE_BUILDER_URL").is_none(),
        "choose local or external builder"
    );
    let token = random_token(48);
    let mut cmd = tokio::process::Command::new(std::env::current_exe()?);
    cmd.env_clear()
        .current_dir(std::env::temp_dir())
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("TOOLSITE_ROLE", "builder")
        .env("TOOLSITE_BUILDER_TOKEN", &token)
        .env("TOOLSITE_BUILDER_LOCAL", "1")
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped());
    for var in ["TOOLSITE_BUILDER_CACHE", "RUSTUP_HOME"] {
        if let Some(value) = std::env::var_os(var) {
            cmd.env(var, value);
        }
    }
    if let Ok(user) = std::env::var("TOOLSITE_BUILD_USER") {
        let id = |flag: &str| -> Result<u32> {
            let result = std::process::Command::new("id")
                .args([flag, "--", &user])
                .output()?;
            ensure!(result.status.success(), "unknown TOOLSITE_BUILD_USER");
            Ok(std::str::from_utf8(&result.stdout)?.trim().parse()?)
        };
        let uid = id("-u")?;
        // SAFETY: geteuid has no arguments or side effects.
        let owner = unsafe { libc::geteuid() };
        ensure!(
            uid != 0 && uid != owner,
            "TOOLSITE_BUILD_USER must be a separate, unprivileged user"
        );
        let meta = data_dir.symlink_metadata()?;
        ensure!(
            meta.is_dir() && meta.uid() == owner && meta.mode() & 0o077 == 0,
            "Toolsite must own its private data directory with mode 0700"
        );
        cmd.gid(id("-g")?).uid(uid);
    } else {
        ensure!(
            std::env::var("TOOLSITE_BUILD_ISOLATION").as_deref() == Ok("none"),
            "set TOOLSITE_BUILD_USER for all,builder. Only a private dev machine should use TOOLSITE_BUILD_ISOLATION=none"
        );
        tracing::warn!(
            "builder shares the server's user. Use only on a private development machine"
        );
    }
    let mut child = cmd
        .spawn()
        .context("cannot launch builder. Switching users requires CAP_SETUID and CAP_SETGID")?;
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let port = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(line) = lines.next_line().await? {
            if let Some(raw) = line.strip_prefix("toolsite-builder-ready ") {
                return Ok(raw.parse::<u16>()?);
            }
        }
        bail!("local builder failed to start")
    })
    .await??;
    super::set_endpoint(format!("http://127.0.0.1:{port}"), token)?;
    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::bundle::forged::tarball;
    use axum::body::Body;
    use tower::ServiceExt;

    #[test]
    fn refuses_platform_credentials() {
        for key in [
            "DATABASE_URL",
            "TOOLSITE_APPS_DATABASE_URL",
            "TOOLSITE_SECRET_KEY",
            "TOOLSITE_LOGIN_MICROSOFT_CLIENT_SECRET",
            "TOOLSITE_GITHUB_APP_PRIVATE_KEY",
            "TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY",
            "TOOLSITE_MCP_TOKEN",
            "SECRET_ACCESS_KEY",
        ] {
            assert!(forbidden(key), "{key}");
        }
        assert!(!forbidden("TOOLSITE_BUILDER_TOKEN"));
    }

    #[tokio::test]
    async fn only_health_and_authenticated_build_exist() {
        let cache = tempfile::tempdir().unwrap();
        let server = router(Server {
            token: "test-token".into(),
            cache: Arc::new(cache.path().to_owned()),
            busy: Arc::new(Semaphore::new(1)),
        });
        for (path, expected) in [("/healthz", 200), ("/mcp", 404), ("/", 404)] {
            let req = Request::get(path).body(Body::empty()).unwrap();
            assert_eq!(
                server.clone().oneshot(req).await.unwrap().status(),
                expected
            );
        }
        for credential in ["", "Bearer wrong", "Bearer test-tokeN", "Basic test-token"] {
            let req = Request::post("/build")
                .header(header::AUTHORIZATION, credential)
                .body(Body::empty())
                .unwrap();
            assert_eq!(server.clone().oneshot(req).await.unwrap().status(), 401);
        }
        let invalid = Request::post("/build")
            .header(header::AUTHORIZATION, "Bearer test-token")
            .header("x-toolsite-app", "../outside")
            .body(Body::empty())
            .unwrap();
        assert_eq!(server.oneshot(invalid).await.unwrap().status(), 400);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn source_ticket_builds_static_assets_without_exposing_project_files() {
        use crate::{
            config::Config,
            platform::upload::{self, UploadTicket},
            runtime::wasm::Runtime,
        };
        let temp = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let token = random_token(48);
        let server = router(Server {
            token: token.clone().into(),
            cache: Arc::new(cache.path().to_owned()),
            busy: Arc::new(Semaphore::new(1)),
        });
        tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
        super::super::set_endpoint(endpoint, token).unwrap();
        let config = Arc::new(Config::local(temp.path().to_owned(), "mcp"));
        let runtime = Runtime::new().unwrap();
        let ticket = upload::issue_ticket(
            &config,
            &UploadTicket {
                slug: "demo".into(),
                user: None,
                project: None,
            },
            Duration::from_secs(60),
        )
        .await
        .unwrap();
        let router = crate::build_router(config.clone(), runtime.clone());
        let source = tarball(&[
            ("index.html", "built"),
            ("toolsite.toml", "slug = 'demo'"),
            ("README.md", "private"),
        ]);
        let req = Request::put(format!("/upload/{ticket}?source&build"))
            .body(Body::from(source))
            .unwrap();
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 202);
        let text = String::from_utf8(to_bytes(response.into_body(), 1024).await.unwrap().to_vec())
            .unwrap();
        let id = text.split_whitespace().nth(1).unwrap();
        let status = tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let record = super::super::lookup(&config, None, Some(id)).await.unwrap();
                let status = serde_json::json!(record);
                if !status["finished"].is_null() {
                    break status;
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(status["status"], "published", "{status}");
        assert_eq!(
            super::super::lookup(&config, Some("demo"), None)
                .await
                .unwrap()
                .id,
            id
        );
        assert!(cache.path().join("demo").is_dir());
        assert_eq!(
            fs::read(temp.path().join("demo/index.html")).unwrap(),
            b"built"
        );
        assert!(!temp.path().join("demo/toolsite.toml").exists());
        assert!(!temp.path().join("demo/README.md").exists());
        let first = super::super::reserve(
            &config,
            &runtime,
            "queue",
            super::super::Origin::Publisher(None),
        )
        .await
        .unwrap();
        assert!(
            super::super::reserve(
                &config,
                &runtime,
                "queue",
                super::super::Origin::Publisher(None)
            )
            .await
            .is_err()
        );
        drop(first);
    }
}
