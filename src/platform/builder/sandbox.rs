//! Linux only. Enforce the filesystem allowlist across exec and descendants.
//! ABI 3 adds TRUNCATE, which earlier kernels leave unrestricted.
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{fs::OpenOptionsExt, process::CommandExt},
    },
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const EXEC: u64 = 1;
const WRITE: u64 = 2;
const READ: u64 = 4;
const LIST: u64 = 8;
const TRUNCATE: u64 = 1 << 14;
const ACCESS: u64 = (1 << 15) - 1;
const WORK: u64 = ACCESS & !(1 << 6 | 1 << 9 | 1 << 10 | 1 << 11); // no devices, sockets or FIFOs

#[repr(C, packed)]
struct Rule {
    allowed: u64,
    parent: i32,
}

fn checked(n: libc::c_long) -> io::Result<libc::c_long> {
    if n < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(n)
    }
}

pub(super) fn supported() -> Result<()> {
    // SAFETY: VERSION does not dereference an attribute pointer.
    let abi = unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, 0usize, 0usize, 1u32) };
    ensure!(
        abi >= 3,
        "build scripts need Linux Landlock ABI 3 or later and permission to use it"
    );
    Ok(())
}

fn rules(work: &Path, cache: &Path) -> Result<OwnedFd> {
    supported()?;
    // SAFETY: first ABI ruleset attribute is a single u64. The syscall
    // returns an owned close-on-exec descriptor.
    let fd = unsafe {
        let fd = checked(libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &ACCESS,
            8usize,
            0u32,
        ))?;
        OwnedFd::from_raw_fd(fd as i32)
    };
    let allow = |path: &Path, access: u64| -> Result<()> {
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_PATH)
            .open(path)?;
        let rule = Rule {
            allowed: access,
            parent: file.as_raw_fd(),
        };
        // SAFETY: both descriptors and packed path_beneath struct remain live.
        unsafe {
            checked(libc::syscall(
                libc::SYS_landlock_add_rule,
                fd.as_raw_fd(),
                1u32,
                &rule,
                0u32,
            ))?;
        }
        Ok(())
    };
    for dir in [
        "/usr",
        "/bin",
        "/lib",
        "/lib64",
        "/etc/ssl/certs",
        "/etc/alternatives",
    ]
    .map(Path::new)
    {
        if dir.is_dir() {
            allow(dir, READ | LIST | EXEC)?;
        }
    }
    for file in [
        "/etc/hosts",
        "/etc/resolv.conf",
        "/etc/nsswitch.conf",
        "/etc/ld.so.cache",
        "/etc/localtime",
        "/etc/ssl/openssl.cnf",
        "/dev/urandom",
        "/dev/random",
        "/proc/cpuinfo",
        "/proc/meminfo",
        "/proc/stat",
    ]
    .map(Path::new)
    {
        if file.exists() {
            allow(file, READ)?;
        }
    }
    allow(Path::new("/dev/null"), READ | WRITE | TRUNCATE)?;
    allow(work, WORK)?;
    allow(cache, WORK)?;
    Ok(fd)
}

pub(super) struct Job<'a> {
    pub dir: &'a Path,
    pub cache: &'a Path,
    pub env: &'a std::collections::BTreeMap<String, String>,
    pub deadline: Instant,
    pub log: String,
}

impl Job<'_> {
    pub fn run(&mut self, cmd: &mut Command) -> Result<()> {
        ensure!(Instant::now() < self.deadline, "build timed out");
        let name = cmd.get_program().to_string_lossy().to_string();
        let base = cmd
            .get_envs()
            .find(|(key, _)| *key == "TOOLSITE_BASE_PATH")
            .and_then(|(_, v)| v)
            .context("missing app base path")?
            .to_owned();
        let policy = rules(self.dir, self.cache)?;
        let mut output = tempfile::tempfile()?;
        cmd.env_clear()
            .envs(self.env)
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.dir)
            .env("TMPDIR", self.dir.join("tmp"))
            .env("TOOLSITE_BASE_PATH", base)
            .env("CARGO_HOME", self.cache.join("cargo"))
            // Keep intermediate dependencies per app while the final .wasm
            // still lands in this build's fresh handler/target.
            .env("CARGO_BUILD_BUILD_DIR", self.cache.join("intermediate"))
            .env("npm_config_cache", self.cache.join("npm"))
            .env("BUN_INSTALL_CACHE_DIR", self.cache.join("bun"))
            .env("YARN_CACHE_FOLDER", self.cache.join("yarn"))
            .env(
                "RUSTUP_HOME",
                std::env::var_os("RUSTUP_HOME").unwrap_or_else(|| "/usr/local/rustup".into()),
            )
            .env("CARGO_BUILD_JOBS", "2")
            .env("CI", "true")
            .current_dir(self.dir.join("project"))
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output.try_clone()?)
            .process_group(0);
        // SAFETY: only async-signal-safe system calls between fork and exec.
        unsafe {
            cmd.pre_exec(move || {
                for (resource, limit) in [
                    (libc::RLIMIT_CORE, 0),
                    // V8 and native build tools reserve more virtual address space than
                    // their resident memory. Compose also caps the entire service at 4 GiB.
                    (libc::RLIMIT_AS, 8_u64 << 30),
                    (libc::RLIMIT_NPROC, 128),
                    (libc::RLIMIT_FSIZE, 256 << 20),
                    (libc::RLIMIT_NOFILE, 1024),
                    (libc::RLIMIT_CPU, 600),
                ] {
                    let cap = libc::rlimit {
                        rlim_cur: limit as _,
                        rlim_max: limit as _,
                    };
                    if libc::setrlimit(resource, &cap) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                    return Err(io::Error::last_os_error());
                }
                checked(libc::syscall(
                    libc::SYS_landlock_restrict_self,
                    policy.as_raw_fd(),
                    0u32,
                ))?;
                Ok(())
            });
        }
        let mut child = cmd
            .spawn()
            .with_context(|| format!("cannot start {name}, check toolchain and build limits"))?;
        let outcome = (|| -> Result<()> {
            loop {
                ensure!(Instant::now() < self.deadline, "build timed out");
                ensure!(output.metadata()?.len() <= 8 << 20, "too much build output");
                if let Some(status) = child.try_wait()? {
                    if !status.success() {
                        bail!("{name} exited with {status}");
                    }
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        })();
        // SAFETY: process_group(0) made this child leader of its own group.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        let _ = child.wait();
        let end = output.metadata()?.len();
        output.seek(SeekFrom::Start(end.saturating_sub(super::LOG_BYTES as u64)))?;
        let mut bytes = Vec::new();
        output
            .take(super::LOG_BYTES as u64)
            .read_to_end(&mut bytes)?;
        self.log.push_str(&String::from_utf8_lossy(&bytes));
        outcome
    }
}
