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
        "x-toolsite-probe",
        "x-toolsite-proof",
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
    // HTTP/2 permits splitting Cookie across multiple fields. RFC 9113
    // requires combining them with "; " when translating to HTTP/1.1.
    if request.version() == Version::HTTP_2 && request.headers().get_all(header::COOKIE).iter().count() > 1 {
        let cookies = request
            .headers()
            .get_all(header::COOKIE)
            .iter()
            .map(|value| value.to_str().map_err(|_| bad))
            .collect::<Result<Vec<_>, _>>()?
            .join("; ");
        let mut value = HeaderValue::from_str(&cookies).map_err(|_| bad)?;
        value.set_sensitive(true);
        request.headers_mut().insert(header::COOKIE, value);
    }
    let headers = request.headers_mut();
    let untrusted: Vec<_> = headers
        .keys()
        .filter(|name| {
            let key = name.as_str();
            (key.starts_with("x-toolsite-") && !matches!(key,"x-toolsite-fetch"|"x-toolsite-form"|"x-toolsite-commit"|"x-toolsite-message"))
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
#[cfg(test)]
pub async fn forward(request: Request, target: SocketAddr, token: &str) -> Response {
    forward_with_timeout(request, target, token, Duration::from_secs(65)).await
}

pub async fn forward_with_timeout(mut request: Request, target: SocketAddr, token: &str, deadline: Duration) -> Response {
    let downstream = match prepare(&mut request, target, token) {
        Ok(upgrade) => upgrade,
        Err(status) => return status.into_response(),
    };
    let mut response = match timeout(deadline, CLIENT.request(request)).await {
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::to_bytes, extract::WebSocketUpgrade, routing::get};
    use futures_util::{SinkExt, StreamExt};
    use tokio::net::TcpListener;

    async fn serve(routes: Router) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
        address
    }

    #[test]
    fn forwarded_requests_keep_the_public_authority_and_drop_connection_state() {
        let target = "[::1]:8081".parse().unwrap();
        let mut request = Request::post("https://notes.example.org:9443/p/notes/save?x=a%2Bb")
            .version(Version::HTTP_2)
            .header("cookie", "app=test")
            .header("cookie", "context=notes")
            .header("authorization", "Bearer example")
            .header("x-forwarded-for", "example")
            .header("x-toolsite-probe", "example")
            .header(TOKEN_HEADER, "old")
            .header("connection", "custom, keep-alive")
            .header("connection", "second")
            .header("custom", "remove")
            .header("second", "remove")
            .body(Body::empty())
            .unwrap();
        assert!(prepare(&mut request, target, "internal").unwrap().is_none());
        assert_eq!(request.version(), Version::HTTP_11);
        assert_eq!(request.uri(), "http://[::1]:8081/p/notes/save?x=a%2Bb");
        let headers = request.headers();
        assert_eq!(headers.len(), 4);
        assert_eq!(headers[header::HOST], "notes.example.org:9443");
        assert_eq!(headers[header::COOKIE], "app=test; context=notes");
        assert_eq!(headers[header::AUTHORIZATION], "Bearer example");
        assert_eq!(headers[TOKEN_HEADER], "internal");
        assert!(headers[TOKEN_HEADER].is_sensitive());
    }

    #[test]
    fn ambiguous_routing_and_origin_are_rejected() {
        let target = "127.0.0.1:8081".parse().unwrap();
        for mut request in [
            Request::get("http://one.example/p/test").header("host", "two.example"),
            Request::get("/p/test")
                .header("host", "one.example")
                .header("connection", "origin"),
        ]
        .map(|builder| builder.body(Body::empty()).unwrap())
        {
            assert_eq!(
                prepare(&mut request, target, "internal").unwrap_err(),
                StatusCode::BAD_REQUEST
            );
        }
    }

    #[tokio::test]
    async fn probe_requires_success_and_proof_and_never_sends_credentials() {
        let worker = serve(Router::new().route(
            "/healthz",
            get(|headers: HeaderMap| async move {
                assert!(!headers.contains_key(TOKEN_HEADER));
                match headers["x-toolsite-probe"].to_str().unwrap() {
                    "ok" => ([("x-toolsite-proof", "proof")], "ok").into_response(),
                    "wrong" => (StatusCode::FORBIDDEN, [("x-toolsite-proof", "proof")]).into_response(),
                    _ => "ok".into_response(),
                }
            }),
        ))
        .await;
        assert_eq!(probe(worker, "ok").await.as_deref(), Some("proof"));
        assert_eq!(probe(worker, "wrong").await, None);
        assert_eq!(probe(worker, "missing").await, None);
    }

    #[tokio::test]
    async fn ordinary_responses_keep_status_cookies_and_body() {
        let worker = serve(Router::new().fallback(|request: Request| async move {
            assert_eq!(request.headers()[TOKEN_HEADER], "internal");
            assert_eq!(request.headers()[header::HOST], "notes.example");
            assert_eq!(request.uri(), "/p/notes?draft=1");
            Response::builder()
                .status(StatusCode::CREATED)
                .header("connection", "custom")
                .header("custom", "remove")
                .header(TOKEN_HEADER, "remove")
                .header("set-cookie", "a=1")
                .header("set-cookie", "b=2")
                .body(request.into_body())
                .unwrap()
        }))
        .await;
        let request = Request::post("/p/notes?draft=1")
            .header("host", "notes.example")
            .body(Body::from("hello"))
            .unwrap();
        let response = forward(request, worker, "internal").await;
        assert_eq!(response.status(), StatusCode::CREATED);
        assert_eq!(response.headers().get_all(header::SET_COOKIE).iter().count(), 2);
        assert!(!response.headers().contains_key("custom"));
        assert!(!response.headers().contains_key(TOKEN_HEADER));
        assert_eq!(to_bytes(response.into_body(), 10).await.unwrap(), "hello");
    }

    #[tokio::test]
    async fn the_first_event_arrives_while_the_stream_is_still_open() {
        let worker = serve(Router::new().fallback(|| async {
            let event = Ok::<_, std::convert::Infallible>("data: ready\n\n");
            Body::from_stream(futures_util::stream::iter([event]).chain(futures_util::stream::pending()))
        }))
        .await;
        let request = Request::get("/p/notes/events")
            .header("host", "notes.example")
            .body(Body::empty())
            .unwrap();
        timeout(Duration::from_secs(5), async {
            let response = forward(request, worker, "internal").await;
            let mut events = response.into_body().into_data_stream();
            assert_eq!(events.next().await.unwrap().unwrap(), "data: ready\n\n");
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_declined_websocket_stays_an_http_response() {
        let worker = serve(Router::new().fallback(|| async { (StatusCode::FORBIDDEN, "denied") })).await;
        let request = Request::get("/p/notes")
            .header("host", "notes.example")
            .header("connection", "upgrade")
            .header("upgrade", "websocket")
            .body(Body::empty())
            .unwrap();
        let response = forward(request, worker, "internal").await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(!response.headers().contains_key(header::UPGRADE));
        assert_eq!(to_bytes(response.into_body(), 16).await.unwrap(), "denied");
    }

    #[tokio::test]
    async fn websocket_is_bridged_after_the_worker_accepts() {
        let worker = serve(Router::new().route(
            "/p/notes",
            get(|headers: HeaderMap, ws: WebSocketUpgrade| async move {
                assert_eq!(headers[TOKEN_HEADER], "internal");
                ws.on_upgrade(|mut socket| async move {
                    let message = socket.recv().await.unwrap().unwrap();
                    socket.send(message).await.unwrap();
                })
            }),
        ))
        .await;
        let edge = serve(Router::new().fallback(move |request: Request| forward(request, worker, "internal"))).await;
        timeout(Duration::from_secs(5), async {
            let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{edge}/p/notes"))
                .await
                .unwrap();
            ws.send("echo".into()).await.unwrap();
            assert_eq!(ws.next().await.unwrap().unwrap().into_text().unwrap(), "echo");
        })
        .await
        .unwrap();
    }
}
