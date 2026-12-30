//! Control owns scheduling and stateful apps. Workers run the normal public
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

pub(super) fn local_only(meta: &PageMeta) -> bool {
    meta.resident.is_some() || !meta.sockets.is_empty() || !meta.ports.is_empty()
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
    let Some((time, signature)) = token.split_once('.') else {
        return false;
    };
    time.parse::<u64>().is_ok_and(|sent| sent.abs_diff(now()) <= 15)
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

async fn select(state: &AppState, pool: &str, cluster: &Cluster) -> Option<(String, SocketAddr)> {
    let candidates = cluster
        .candidates(&state.config.stores, pool)
        .await
        .map_err(|e| {
            tracing::warn!(pool, error=%e, "worker discovery failed");
        })
        .ok()?;
    // Retry only a credential-free health check, never the app request.
    for (id, addr) in candidates.into_iter().take(3) {
        let challenge = slug::random_token(32);
        if let Some(proof) = transport::probe(addr, &challenge).await
            && verified(mac(cluster, &["probe", &id, &challenge]), &proof)
        {
            return Some((id, addr));
        }
    }
    None
}

async fn route(state: &AppState, pool: &str, request: Request, timeout: Duration) -> Response {
    let Some(cluster) = &state.config.stores.cluster else {
        return unavailable();
    };
    let Some((id, addr)) = select(state, pool, cluster).await else {
        return unavailable();
    };
    let time = now().to_string();
    let Some(m) = request_mac(cluster, &id, &time, &request) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let token = format!("{time}.{}", sign(m));
    transport::forward_with_timeout(request, addr, &token, timeout + Duration::from_secs(5)).await
}

async fn worker(state: &AppState, req: Request, next: Next, token: &str, challenge: &str) -> Response {
    let stores = &state.config.stores;
    let (Some(cluster), Some(runner)) = (&stores.cluster, &stores.runner) else {
        return unavailable();
    };
    let path = req.uri().path();
    if path == "/healthz" && req.method() == Method::GET {
        if challenge.len() == 32 && slug::valid_segment(challenge) {
            return ([(PROOF, sign(mac(cluster, &["probe", &runner.id, challenge])))], "ok").into_response();
        }
        return "ok".into_response();
    }
    if !authorized(cluster, &runner.id, &req, token) {
        return StatusCode::NOT_FOUND.into_response();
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
    let Ok(meta) = catalog::of(&state.config).meta(app).await else {
        return unavailable();
    };
    if local_only(&meta) || pool_for(&meta) != runner.pool {
        return unavailable();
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
        Role::Worker => {
            return worker(
                &state,
                req,
                next,
                token.as_ref().and_then(|v| v.to_str().ok()).unwrap_or_default(),
                challenge.as_ref().and_then(|v| v.to_str().ok()).unwrap_or_default(),
            )
            .await;
        }
        Role::Control | Role::Http => {}
    }
    let path = req.uri().path();
    if !path.starts_with("/p/") {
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
    if local_only(&meta) {
        return next.run(req).await;
    }
    let limit = state.config.limits.effective(meta.limits.as_ref()).request.wall_clock;
    route(&state, pool_for(&meta), req, limit).await
}

pub(super) async fn run_job(state: &AppState, app: &str, name: &str) -> Result<String, String> {
    match state.config.stores.role {
        Role::Control => {}
        Role::Http => return Err("jobs require a persistent Toolsite server".into()),
        _ => return schedule::execute_job(state, app, name).await,
    }
    let meta = catalog::of(&state.config).meta(app).await?;
    if local_only(&meta) {
        return schedule::execute_job(state, app, name).await;
    }
    if !super::export::valid_app(app) || !slug::valid_segment(name) {
        return Err("invalid job name or app".into());
    }
    let req = Request::post(format!("{JOB_PREFIX}{app}/{name}"))
        .header(header::HOST, "worker.internal")
        .body(Body::empty())
        .map_err(|e| e.to_string())?;
    let limit = state.config.limits.effective(meta.limits.as_ref()).job.wall_clock;
    let response = route(state, pool_for(&meta), req, limit).await;
    if response.status() != StatusCode::OK {
        return Ok(format!("failed: worker unavailable ({})", response.status()));
    }
    let result = to_bytes(response.into_body(), 65536)
        .await
        .ok()
        .and_then(|b| String::from_utf8(b.to_vec()).ok());
    Ok(result.unwrap_or_else(|| "failed: invalid worker response".into()))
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
