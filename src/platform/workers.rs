//! Edges route public traffic. Workers run the normal public
//! router, including its auth checks. Use a private network or an mTLS mesh.
use super::{app_hosts, schedule, worker_transport as transport};
pub use crate::state::placement::Role;
use crate::{
    AppState,
    content::{catalog, slug, store::PageMeta},
    state::{placement::Cluster, runners::DEFAULT_POOL},
};
use axum::{
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use data_encoding::HEXLOWER;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::{
    net::SocketAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Verified transport information. Account identity is always loaded
/// separately by the destination's own session middleware.
#[derive(Clone, Debug)]
pub struct EdgeFacts {
    pub edge: String,
    pub scheme: String,
}

const JOB_PREFIX: &str = "/_toolsite/job/";
const PROBE: &str = "x-toolsite-probe";
const PROOF: &str = "x-toolsite-proof";

pub fn validate_pool(value: &str) -> Result<(), String> {
    if !(1..=63).contains(&value.len())
        || value.starts_with('-')
        || value.ends_with('-')
        || !value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("worker pool must be a lowercase DNS label of 1 to 63 characters".into());
    }
    Ok(())
}

pub(super) fn pool_for(meta: &PageMeta) -> &str {
    meta.worker_pool.as_deref().unwrap_or(DEFAULT_POOL)
}

fn mac(cluster: &Cluster, parts: &[&str]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(&cluster.key).expect("32-byte key");
    for field in parts {
        mac.update(&(field.len() as u64).to_be_bytes());
        mac.update(field.as_bytes());
    }
    mac
}

fn sign(mac: Hmac<Sha256>) -> String {
    HEXLOWER.encode(&mac.finalize().into_bytes())
}
fn verified(mac: Hmac<Sha256>, signature: &str) -> bool {
    signature.len() == 64
        && HEXLOWER
            .decode(signature.as_bytes())
            .is_ok_and(|bytes| mac.verify_slice(&bytes).is_ok())
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn request_mac(cluster: &Cluster, id: &str, time: &str, request: &Request) -> Option<Hmac<Sha256>> {
    let host = app_hosts::host_of(request).ok()??;
    let path = request.uri().path_and_query()?.as_str();
    Some(mac(
        cluster,
        &["request", id, time, request.method().as_str(), &host, path],
    ))
}
fn authorized(cluster: &Cluster, id: &str, request: &Request, token: &str) -> bool {
    let Some((time, signature)) = token.rsplit_once('.') else {
        return false;
    };
    time.split('|')
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .is_some_and(|sent| sent.abs_diff(now()) <= 15)
        && request_mac(cluster, id, time, request).is_some_and(|m| verified(m, signature))
}
fn unavailable() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(header::RETRY_AFTER, "2")],
        "worker unavailable",
    )
        .into_response()
}

async fn select(
    state: &AppState,
    pool: &str,
    cluster: &Cluster,
    app: &str,
    resident: bool,
    control: bool,
) -> Option<(String, SocketAddr)> {
    let candidates = cluster
        .candidates(&state.config.stores, pool, app, resident, control)
        .await
        .map_err(|e| {
            tracing::warn!(pool, error=%e, "worker discovery failed");
        })
        .ok()?;
    // Retry only a credential-free health check, never the app request.
    for (id, addr) in candidates.into_iter().take(3) {
        let challenge = slug::random_token(32);
        if let Some(proof) = transport::probe(addr, &challenge).await
            && verified(mac(cluster, &["probe", &id, &addr.to_string(), &challenge]), &proof)
        {
            return Some((id, addr));
        }
    }
    None
}

pub(crate) async fn stream_target(state: &AppState, app: &str) -> Result<(String, SocketAddr), String> {
    let meta = catalog::of(&state.config).meta(app).await?;
    let cluster = state
        .config
        .stores
        .cluster
        .as_ref()
        .ok_or("worker discovery unavailable")?;
    select(state, pool_for(&meta), cluster, app, meta.resident.is_some(), false)
        .await
        .ok_or_else(|| "worker unavailable".into())
}

async fn accepts(state: &AppState, app: &str) -> bool {
    let stores = &state.config.stores;
    let Some(runner) = &stores.runner else { return false };
    let Ok(meta) = catalog::of(&state.config).meta(app).await else {
        return false;
    };
    pool_for(&meta) == runner.pool && (meta.resident.is_none() || super::homes::admit(&state.config, app).await)
}

pub(crate) async fn accepts_stream(state: &AppState, app: &str) -> bool {
    state.config.stores.role == Role::Worker && super::export::valid_app(app) && accepts(state, app).await
}

async fn route(state: &AppState, target: Option<(&str, &PageMeta)>, request: Request, timeout: Duration) -> Response {
    let Some(cluster) = &state.config.stores.cluster else {
        return unavailable();
    };
    let (pool, app, resident, control) = match target {
        Some((app, meta)) => (pool_for(meta), app, meta.resident.is_some(), false),
        None => (DEFAULT_POOL, "control", false, true),
    };
    let Ok(_permit) = cluster.admission.try_acquire() else {
        return unavailable();
    };
    let Some((id, addr)) = select(state, pool, cluster, app, resident, control).await else {
        return unavailable();
    };
    // Only the actual socket peer is authoritative. Never treat a browser's
    // Forwarded header as proof of its address behind an upstream proxy.
    let peer = request
        .extensions()
        .get::<axum::extract::ConnectInfo<SocketAddr>>()
        .map(|v| v.0.to_string())
        .unwrap_or_default();
    let scheme = if state
        .config
        .base_url
        .as_deref()
        .is_some_and(|s| s.starts_with("https://"))
    {
        "https"
    } else {
        "http"
    };
    let gateway = state.config.stores.runner.as_ref().map_or("", |r| r.id.as_str());
    let time = format!("{}|{gateway}|{scheme}|{peer}", now());
    let Some(m) = request_mac(cluster, &id, &time, &request) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let token = format!("{time}.{}", sign(m));
    transport::forward_with_timeout(request, addr, &token, timeout + Duration::from_secs(5)).await
}

async fn worker(state: &AppState, mut req: Request, next: Next, token: &str, challenge: &str) -> Response {
    let stores = &state.config.stores;
    let (Some(cluster), Some(runner)) = (&stores.cluster, &stores.runner) else {
        return unavailable();
    };
    let Ok(_permit) = cluster.admission.try_acquire() else {
        return unavailable();
    };
    if cluster.draining.is_cancelled() {
        return unavailable();
    }
    let path = req.uri().path();
    if path == "/healthz" && req.method() == Method::GET {
        if challenge.len() == 32 && slug::valid_segment(challenge) {
            let Some(ip) = runner.address.as_deref().and_then(|s| s.parse().ok()) else {
                return unavailable();
            };
            let addr = SocketAddr::new(ip, runner.internal_port);
            return (
                [(
                    PROOF,
                    sign(mac(cluster, &["probe", &runner.id, &addr.to_string(), challenge])),
                )],
                "ok",
            )
                .into_response();
        }
        return "ok".into_response();
    }
    if !authorized(cluster, &runner.id, &req, token) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Some((facts, _)) = token.rsplit_once('.') {
        let mut parts = facts.split('|').skip(1);
        if let (Some(edge), Some(scheme), Some(peer)) = (parts.next(), parts.next(), parts.next()) {
            if let Ok(remote) = peer.parse::<SocketAddr>() {
                req.extensions_mut().insert(axum::extract::ConnectInfo(remote));
            }
            req.extensions_mut().insert(EdgeFacts {
                edge: edge.into(),
                scheme: scheme.into(),
            });
        }
    }
    let path = req.uri().path();
    if stores.role == Role::Control {
        if path.starts_with("/p/") || path.starts_with(JOB_PREFIX) {
            return StatusCode::MISDIRECTED_REQUEST.into_response();
        }
        return next.run(req).await;
    }
    let job = path
        .strip_prefix(JOB_PREFIX)
        .and_then(|s| s.split_once('/'))
        .filter(|(app, name)| {
            req.method() == Method::POST && super::export::valid_app(app) && slug::valid_segment(name)
        });
    let Some(app) = job.map(|(app, _)| app).or_else(|| app_hosts::app_in_path(path)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !accepts(state, app).await {
        return StatusCode::MISDIRECTED_REQUEST.into_response();
    }
    if let Some((_, name)) = job {
        return match schedule::execute_job(state, app, name).await {
            Ok(status) => status.into_response(),
            Err(e) => format!("failed: {e}").into_response(),
        };
    }
    next.run(req).await
}

pub(crate) async fn dispatch(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let token = req.headers_mut().remove(transport::TOKEN_HEADER);
    let challenge = req.headers_mut().remove(PROBE);
    req.headers_mut().remove(PROOF);
    let role = state.config.stores.role;
    match role {
        Role::All => return next.run(req).await,
        Role::Worker | Role::Control => {
            return worker(
                &state,
                req,
                next,
                token.as_ref().and_then(|v| v.to_str().ok()).unwrap_or_default(),
                challenge.as_ref().and_then(|v| v.to_str().ok()).unwrap_or_default(),
            )
            .await;
        }
        Role::Edge | Role::ControlEdge | Role::Http => {}
    }
    let path = req.uri().path();
    if path.starts_with(JOB_PREFIX) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !path.starts_with("/p/") {
        if role == Role::Edge && path != "/healthz" {
            return route(&state, None, req, Duration::from_secs(300)).await;
        }
        return next.run(req).await;
    }
    let Some(app) = app_hosts::app_in_path(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(meta) = catalog::of(&state.config).meta(app).await else {
        return unavailable();
    };
    if role == Role::Http {
        if meta.resident.is_some() || !meta.ports.is_empty() {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        return next.run(req).await;
    }
    let app = app.to_owned();
    let limit = state.config.limits.effective(meta.limits.as_ref()).request.wall_clock;
    route(&state, Some((&app, &meta)), req, limit).await
}

pub(super) async fn run_job(state: &AppState, app: &str, name: &str) -> Result<String, String> {
    match state.config.stores.role {
        Role::Control | Role::ControlEdge => {}
        Role::Http => return Err("jobs require a persistent Toolsite server".into()),
        _ => return schedule::execute_job(state, app, name).await,
    }
    let meta = catalog::of(&state.config).meta(app).await?;
    if !super::export::valid_app(app) || !slug::valid_segment(name) {
        return Err("invalid job name or app".into());
    }
    let req = Request::post(format!("{JOB_PREFIX}{app}/{name}"))
        .header(header::HOST, "worker.internal")
        .body(Body::empty())
        .map_err(|e| e.to_string())?;
    let limit = state.config.limits.effective(meta.limits.as_ref()).job.wall_clock;
    let response = route(state, Some((app, &meta)), req, limit).await;
    if response.status() != StatusCode::OK {
        return Ok(format!("failed: worker unavailable ({})", response.status()));
    }
    let result = to_bytes(response.into_body(), 65536)
        .await
        .ok()
        .and_then(|b| String::from_utf8(b.to_vec()).ok());
    Ok(result.unwrap_or_else(|| "failed: invalid worker response".into()))
}

pub async fn finish_drain(config: &crate::Config) {
    let Some(cluster) = &config.stores.cluster else { return };
    let homes = std::mem::take(&mut *cluster.homes.lock().unwrap());
    for (app, (lease, _)) in homes {
        config.residents.stop(&app);
        config.connections.close_app(&app);
        let _ = config.stores.leases.release(&lease).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Backend, Stores, runners::Runner};
    use std::sync::Arc;

    #[test]
    fn credentials_bind_the_worker_origin_method_and_target_and_expire() {
        let runner = Arc::new(Runner::new(Role::Worker.labels(), "default", None, 8081));
        let stores = Stores::new(
            Backend::Files,
            Some(runner),
            Some("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="),
        )
        .unwrap();
        let cluster = stores.cluster.unwrap();
        let req = |method, host, path| {
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::HOST, host)
                .body(Body::empty())
                .unwrap()
        };
        let original = req("GET", "site.test", "/p/demo/?id=1");
        let signed = |time: String| {
            format!(
                "{time}.{}",
                sign(request_mac(&cluster, "w1", &time, &original).unwrap())
            )
        };
        let token = signed(now().to_string());
        assert!(authorized(&cluster, "w1", &original, &token));
        let forwarded = signed(format!("{}|edge|https|10.0.0.7:1234", now()));
        assert!(authorized(&cluster, "w1", &original, &forwarded));
        assert!(!authorized(
            &cluster,
            "w1",
            &original,
            &forwarded.replace("10.0.0.7", "10.0.0.8")
        ));
        assert!(!authorized(&cluster, "w2", &original, &token));
        assert!(!authorized(
            &cluster,
            "w1",
            &original,
            &signed((now() - 60).to_string())
        ));
        for other in [
            req("POST", "site.test", "/p/demo/?id=1"),
            req("GET", "other.test", "/p/demo/?id=1"),
            req("GET", "site.test", "/p/demo/?id=2"),
        ] {
            assert!(!authorized(&cluster, "w1", &other, &token));
        }
        let time = now().to_string();
        let proof = sign(mac(&cluster, &["probe", "w1", &time]));
        assert!(!authorized(&cluster, "w1", &original, &format!("{time}.{proof}")));
    }
}
