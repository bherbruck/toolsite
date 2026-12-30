//! HTTP transport between control and a selected private worker. Routing and
//! authorization live outside this module. A request is sent at most once.

use axum::{
    body::Body,
    extract::Request,
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, Version, header},
    response::{IntoResponse, Response},
};
use hyper::upgrade;
use hyper_util::{
    client::legacy::{Client, connect::HttpConnector},
    rt::{TokioExecutor, TokioIo, TokioTimer},
};
use std::{net::SocketAddr, sync::LazyLock, time::Duration};
use tokio::time::timeout;

pub const TOKEN_HEADER: &str = "x-toolsite-worker-token";

static CLIENT: LazyLock<Client<HttpConnector, Body>> = LazyLock::new(|| {
    let mut connector = HttpConnector::new();
    connector.set_connect_timeout(Some(Duration::from_secs(2)));
    connector.set_nodelay(true);
    Client::builder(TokioExecutor::new())
        .pool_timer(TokioTimer::new())
        .pool_idle_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(16)
        .set_host(false)
        .retry_canceled_requests(false)
        .build(connector)
});

/// Ask a worker to prove its identity before sending credentials or user
/// data. The caller checks the proof against this particular challenge.
pub async fn probe(target: SocketAddr, challenge: &str) -> Option<String> {
    timeout(Duration::from_secs(1), async {
        let request = Request::get(format!("http://{target}/healthz"))
            .header(header::HOST, target.to_string())
            .header("x-toolsite-probe", challenge)
            .body(Body::empty())
            .ok()?;
        let response = CLIENT.request(request).await.ok()?;
        if response.status() != StatusCode::OK {
            return None;
        }
        let proof = response.headers().get("x-toolsite-proof")?.to_str().ok()?.to_owned();
        axum::body::to_bytes(Body::new(response.into_body()), 4096).await.ok()?;
        Some(proof)
    })
    .await
    .ok()
    .flatten()
}

// Each hop owns its framing and connection options. A Connection token must
// never make the worker see a different authority, origin or authentication
// state from the one used for routing. Refuse conflicting instructions.
fn strip_hop_headers(headers: &mut HeaderMap) -> Result<bool, ()> {
    let mut nominated = Vec::new();
    for value in headers.get_all(header::CONNECTION) {
        for token in value
            .to_str()
            .map_err(|_| ())?
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let name = HeaderName::from_bytes(token.as_bytes()).map_err(|_| ())?;
            match name.as_str() {
                "host" | "origin" | "authorization" | "cookie" | "content-length" | "set-cookie" => return Err(()),
                n if n.starts_with("sec-") => return Err(()),
                _ => nominated.push(name),
            }
        }
    }
    let mut upgrades = headers.get_all(header::UPGRADE).iter();
    let websocket = nominated.contains(&header::UPGRADE)
        && upgrades
            .next()
            .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"websocket"))
        && upgrades.next().is_none();
    for name in nominated {
        headers.remove(name);
    }
    for name in [
        "connection",
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "proxy-connection",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
        TOKEN_HEADER,
    ] {
        headers.remove(name);
    }
    Ok(websocket)
}

fn websocket_headers(headers: &mut HeaderMap) {
    headers.insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
    headers.insert(header::UPGRADE, HeaderValue::from_static("websocket"));
}

fn prepare(request: &mut Request, target: SocketAddr, token: &str) -> Result<Option<upgrade::OnUpgrade>, StatusCode> {
    if request.method() == Method::CONNECT {
        return Err(StatusCode::METHOD_NOT_ALLOWED);
    }
    let bad = StatusCode::BAD_REQUEST;
    let host = super::app_hosts::host_of(request)
        .map_err(|_| bad)?
        .filter(|host| !host.is_empty())
        .ok_or(bad)?;
    let path = request.uri().path_and_query().cloned().ok_or(bad)?;
    if !path.path().starts_with('/') {
        return Err(bad);
    }

    // Only the selected address is used for the TCP connection. Preserve
    // the original Host (including an HTTP/2 :authority) for app routing.
    let upgrading = strip_hop_headers(request.headers_mut()).map_err(|_| bad)?;
    let downstream = if upgrading {
        if request.method() != Method::GET || request.version() != Version::HTTP_11 {
            return Err(bad);
        }
        websocket_headers(request.headers_mut());
        Some(upgrade::on(&mut *request))
    } else {
        None
    };
    let headers = request.headers_mut();
    let untrusted: Vec<_> = headers
        .keys()
        .filter(|name| {
            let key = name.as_str();
            key.starts_with("x-toolsite-")
                || key.starts_with("x-forwarded-")
                || matches!(key, "forwarded" | "x-real-ip")
        })
        .cloned()
        .collect();
    for name in untrusted {
        headers.remove(name);
    }
    if token.is_empty() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let mut credential = HeaderValue::from_str(token).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    credential.set_sensitive(true);
    headers.insert(TOKEN_HEADER, credential);
    headers.insert(header::HOST, HeaderValue::from_str(&host).map_err(|_| bad)?);
    *request.uri_mut() = Uri::builder()
        .scheme("http")
        .authority(target.to_string())
        .path_and_query(path)
        .build()
        .map_err(|_| bad)?;
    *request.version_mut() = Version::HTTP_11;
    request.extensions_mut().clear();
    Ok(downstream)
}

/// Stream a request to the chosen worker without buffering the request,
/// the response (which can be SSE), or the contents of a WebSocket.
pub async fn forward(mut request: Request, target: SocketAddr, token: &str) -> Response {
    let downstream = match prepare(&mut request, target, token) {
        Ok(upgrade) => upgrade,
        Err(status) => return status.into_response(),
    };
    // The default site ceiling is 60s. Allow another 5s for the hop. The
    // response body itself can outlive this deadline.
    let mut response = match timeout(Duration::from_secs(65), CLIENT.request(request)).await {
        Err(_) => return StatusCode::GATEWAY_TIMEOUT.into_response(),
        Ok(Err(_)) => return StatusCode::BAD_GATEWAY.into_response(),
        Ok(Ok(response)) => response,
    };

    let Ok(websocket) = strip_hop_headers(response.headers_mut()) else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        let Some(downstream) = downstream.filter(|_| websocket) else {
            return StatusCode::BAD_GATEWAY.into_response();
        };
        let upstream = upgrade::on(&mut response);
        websocket_headers(response.headers_mut());
        tokio::spawn(async move {
            let Ok(Ok((client, worker))) = timeout(Duration::from_secs(10), async {
                tokio::try_join!(downstream, upstream)
            })
            .await
            else {
                return;
            };
            let _ = tokio::io::copy_bidirectional(&mut TokioIo::new(client), &mut TokioIo::new(worker)).await;
        });
    }
    response.extensions_mut().clear();
    response.map(Body::new)
}
