//! Building source is privileged, opt-in work. Only the control process owns
//! storage or publishes files. The builder receives a tarball and a name.
mod archive;
mod control;
#[cfg(target_os = "linux")]
mod sandbox;
mod service;

use anyhow::{Result, ensure};
pub(crate) use control::{Origin, lookup, reserve};
pub use service::{serve, start_local};
use std::sync::OnceLock;

const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(600);
const LOG_BYTES: usize = 16 * 1024;

struct Endpoint {
    url: String,
    token: String,
}
static ENDPOINT: OnceLock<Endpoint> = OnceLock::new();

fn token() -> Result<String> {
    let token = std::env::var("TOOLSITE_BUILDER_TOKEN").unwrap_or_default();
    ensure!(
        token.len() >= 32 && token.bytes().all(|b| b.is_ascii_graphic()),
        "set TOOLSITE_BUILDER_TOKEN to a private random token of at least 32 characters"
    );
    Ok(token)
}

pub fn configure() -> Result<()> {
    let Some(url) = std::env::var("TOOLSITE_BUILDER_URL")
        .ok()
        .filter(|s| !s.is_empty())
    else {
        ensure!(
            std::env::var_os("TOOLSITE_BUILDER_TOKEN").is_none(),
            "set TOOLSITE_BUILDER_URL with TOOLSITE_BUILDER_TOKEN"
        );
        return Ok(());
    };
    let url = url::Url::parse(&url)?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path() == "/",
        "TOOLSITE_BUILDER_URL must be a private HTTP(S) origin"
    );
    set_endpoint(url.origin().ascii_serialization(), token()?)
}

fn set_endpoint(url: String, token: String) -> Result<()> {
    ENDPOINT
        .set(Endpoint { url, token })
        .map_err(|_| anyhow::anyhow!("builder already configured"))
}

fn log_tail(text: &str, token: &str) -> String {
    let clean = text.replace(token, "[redacted]").replace('\0', "");
    clean[clean.ceil_char_boundary(clean.len().saturating_sub(LOG_BYTES))..].to_owned()
}

pub(crate) fn available(config: &crate::config::Config) -> bool {
    use crate::state::placement::Role;
    matches!(
        config.stores.role,
        Role::All | Role::Control | Role::ControlEdge
    ) && ENDPOINT.get().is_some()
}
