//! Deployment policy shared by server startup and the read-only check.
use std::path::Path;
use toolsite::{
    accounts::{mfa, providers},
    config::DEFAULT_GATE,
    content::{origins::AppsDomain, store::normalise_gate},
    state,
};

// Use the same origin for OAuth and the admin links printed by the CLI.
// Render assigns its HTTPS URL only after the Blueprint creates the service.
pub const BASE_URL_VARS: &[&str] = &["TOOLSITE_BASE_URL", "PUBLIC_BASE_URL", "RENDER_EXTERNAL_URL"];

pub struct Security {
    pub base_url: Option<String>,
    pub valid_tokens: Vec<String>,
    pub default_gate: String,
    pub apps: Option<AppsDomain>,
    pub mfa: mfa::Settings,
    pub providers: Vec<providers::Provider>,
    pub passwords: bool,
}

impl Security {
    /// Validate before opening any database, joining the runner registry or
    /// creating a directory. The check command defaults to the internal policy.
    pub fn read(
        read: impl Fn(&[&str]) -> Option<String>,
        data_dir: &Path,
        key: Option<&str>,
        stdio: bool,
        check: bool,
    ) -> Result<Self, String> {
        let profile = read(&["TOOLSITE_SECURITY_PROFILE"]).or_else(|| check.then(|| "internal".into()));
        let strict = match profile.as_deref() {
            None => false,
            Some("demo" | "internal") => true,
            Some(_) => return Err("TOOLSITE_SECURITY_PROFILE must be internal or demo".into()),
        };
        let gate = read(&["TOOLSITE_DEFAULT_ACCESS"]);
        let default_gate = normalise_gate(gate.as_deref().unwrap_or(DEFAULT_GATE))
            .ok_or("TOOLSITE_DEFAULT_ACCESS must be restricted, authenticated or public")?;
        if profile.as_deref() == Some("internal") && default_gate != "restricted" {
            return Err("the internal profile requires TOOLSITE_DEFAULT_ACCESS=restricted".into());
        }

        // Preserve bare hosts and quotes pasted from a deployment dashboard.
        let base_url = read(BASE_URL_VARS)
            .map(|s| s.trim().trim_matches('"').trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .map(|s| if s.contains("://") { s } else { format!("https://{s}") });
        let bearer = read(&["TOOLSITE_MCP_TOKEN", "TOOLSITE_TOKEN", "BEARER_TOKEN", "MCP_TOKEN"]);
        let legacy = read(&[
            "TOOLSITE_MCP_OAUTH_CLIENT_SECRET",
            "TOOLSITE_OAUTH_CLIENT_SECRET",
            "OAUTH_CLIENT_SECRET",
        ]);
        if strict {
            if stdio {
                return Err("deployment profiles require HTTP with sign-in, not --stdio".into());
            }
            if bearer.is_some() || legacy.is_some() {
                return Err(
                    "remove static MCP tokens and legacy OAuth client secrets. Use account sign-in for publishing"
                        .into(),
                );
            }
            let origin = base_url
                .as_deref()
                .and_then(|s| url::Url::parse(s).ok())
                .filter(|u| {
                    u.scheme() == "https"
                        && u.domain().is_some()
                        && u.username().is_empty()
                        && u.password().is_none()
                        && u.path() == "/"
                        && u.query().is_none()
                        && u.fragment().is_none()
                        && u.port() != Some(0)
                })
                .ok_or("set TOOLSITE_BASE_URL to an HTTPS origin with a DNS name")?;
            if Some(origin.origin().ascii_serialization().as_str()) != base_url.as_deref() {
                return Err("use a canonical HTTPS origin for TOOLSITE_BASE_URL without a path or default port".into());
            }
            let key = key.ok_or("provide the site's existing TOOLSITE_SECRET_KEY separately from its volume")?;
            state::strong_key(key).map_err(
                |_| "TOOLSITE_SECRET_KEY must be 32 random bytes in base64. Preserve the key of an existing site",
            )?;
            if data_dir
                .join(".site/secret.key")
                .try_exists()
                .map_err(|_| "cannot check for a local site key")?
            {
                return Err("a local .site/secret.key remains on the volume. Verify and escrow the existing key separately before enabling the profile".into());
            }
        } else if !stdio && bearer.is_none() && base_url.is_none() {
            return Err(
                "set TOOLSITE_BASE_URL for account sign-in or TOOLSITE_MCP_TOKEN for static-token clients".into(),
            );
        }
        if legacy.is_some() {
            tracing::warn!(
                "legacy OAuth client secret still works as a static bearer token. Reconnect clients and remove it"
            );
        }
        let valid_tokens = bearer.into_iter().chain(legacy).collect();

        let apps = read(&["TOOLSITE_APPS_DOMAIN"])
            .map(|domain| AppsDomain::parse(&domain, base_url.as_deref(), read(&["TOOLSITE_APPS_PORT"]).as_deref()))
            .transpose().map_err(|_| "invalid TOOLSITE_APPS_DOMAIN, TOOLSITE_APPS_PORT or site URL. Use a separate apps domain with a valid port")?;
        if strict
            && !apps
                .as_ref()
                .is_some_and(|apps| apps.scheme == "https" && apps.port != Some(0))
        {
            return Err("set TOOLSITE_APPS_DOMAIN to serve each app on its own HTTPS host".into());
        }

        let mfa = mfa::Settings::from_env(
            read(&["TOOLSITE_REQUIRE_MFA"]).as_deref(),
            read(&["TOOLSITE_MFA_FOR_PROVIDERS"]).as_deref(),
        )?;
        if strict && mfa.policy == mfa::Policy::Off {
            return Err("TOOLSITE_REQUIRE_MFA must be admins or everyone for a deployment profile".into());
        }
        let providers = providers::from_env(std::env::vars())?;
        if base_url.is_none() && !providers.is_empty() {
            return Err("TOOLSITE_BASE_URL is required with TOOLSITE_LOGIN_*".into());
        }
        let passwords = match read(&["TOOLSITE_PASSWORDS"])
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            None | Some("") | Some("on") => true,
            Some("off") => false,
            Some(_) => return Err("TOOLSITE_PASSWORDS must be on or off".into()),
        };
        if !passwords && providers.is_empty() {
            return Err("TOOLSITE_PASSWORDS=off needs a sign-in provider (TOOLSITE_LOGIN_*)".into());
        }
        if strict && !providers.is_empty() && !mfa.for_providers {
            tracing::warn!(
                "confirm admin MFA at the identity provider. Toolsite does not check the provider's MFA policy"
            );
        }
        if let Some(profile) = profile {
            tracing::info!(
                profile,
                default_access = default_gate,
                "deployment settings passed local checks"
            );
        }
        Ok(Self {
            base_url,
            valid_tokens,
            default_gate: default_gate.into(),
            apps,
            mfa,
            providers,
            passwords,
        })
    }
}
