//! HTTP response telemetry for selected platform routes. A redirect can
//! mean a completed sign-in, another MFA step, or a return to a form.
//! Record only what the HTTP layer knows. See docs/monitoring.md.

use axum::{
    extract::{MatchedPath, Request},
    http::{Method, StatusCode},
    middleware::Next,
    response::Response,
};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

fn category(method: &Method, route: &str) -> Option<&'static str> {
    match (method, route) {
        (&Method::POST, path) if path.starts_with("/admin/") => Some("admin"),
        (&Method::POST, "/settings") => Some("settings"),
        (&Method::POST, "/register" | "/authorize" | "/token") => Some("auth"),
        (&Method::POST, path) if path.starts_with("/auth/") || path.starts_with("/account/") => Some("auth"),
        (
            &Method::GET,
            "/auth/login/{provider}"
            | "/auth/callback/{provider}"
            | "/auth/logout"
            | "/auth/handoff"
            | "/auth/landing"
            | "/preview/{token}",
        ) => Some("auth"),
        (&Method::PUT | &Method::POST, path) if path.starts_with("/deploy/") || path.starts_with("/upload/") => {
            Some("publish")
        }
        (&Method::POST, "/github/webhook") => Some("publish"),
        _ => None,
    }
}

const WINDOW: Duration = Duration::from_secs(300);

// Two fixed windows per process. Do not retain per-user or per-route data.
#[derive(Default)]
struct Errors {
    auth: Option<(Instant, u32)>,
    publish: Option<(Instant, u32)>,
}

impl Errors {
    fn record(&mut self, category: &str, status: StatusCode, now: Instant) -> Option<(&'static str, u32)> {
        let (window, threshold, alert) = match (category, status.as_u16()) {
            ("auth", 400 | 401 | 403 | 429) => (&mut self.auth, 10, "auth_http_errors"),
            ("publish", 500..=599) => (&mut self.publish, 3, "publish_http_errors"),
            _ => return None,
        };
        let (start, count) = window.get_or_insert((now, 0));
        if now.duration_since(*start) >= WINDOW {
            *start = now;
            *count = 0;
        }
        *count = count.saturating_add(1);
        (*count == threshold).then_some((alert, threshold))
    }
}

fn check_alerts(category: &str, route: &str, status: StatusCode) {
    static ERRORS: Mutex<Errors> = Mutex::new(Errors {
        auth: None,
        publish: None,
    });
    if category == "admin"
        && matches!(
            route,
            "/admin/mfa-reset" | "/admin/platform-role" | "/admin/permissions/lock"
        )
    {
        tracing::warn!(
            target: "toolsite::audit",
            alert = "privileged_admin_request", route = %route, status = status.as_u16(),
            "Review the admin request against planned changes"
        );
    } else if status.is_client_error() || status.is_server_error() {
        let event = ERRORS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record(category, status, Instant::now());
        if let Some((alert, threshold)) = event {
            tracing::warn!(
                target: "toolsite::audit",
                alert = %alert, category = %category, threshold, window_seconds = WINDOW.as_secs(),
                "Review HTTP errors across routes in this category"
            );
        }
    }
}

pub(crate) async fn log_response(request: Request, next: Next) -> Response {
    // MatchedPath is the router's template. Never fall back to the URI,
    // which may contain a ticket, identity, or provider callback code.
    let Some(route) = request.extensions().get::<MatchedPath>() else {
        return next.run(request).await;
    };
    let Some(category) = category(request.method(), route.as_str()) else {
        return next.run(request).await;
    };
    let route = route.clone();
    let method = request.method().clone();
    let response = next.run(request).await;
    tracing::info!(
        target: "toolsite::audit",
        category = %category,
        route = %route.as_str(),
        method = %method,
        status = response.status().as_u16(),
        "http_response"
    );
    check_alerts(category, route.as_str(), response.status());
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::Body,
        middleware,
        routing::{get, post, put},
    };
    use std::io::{Read, Seek};
    use tower::ServiceExt;

    #[test]
    fn error_windows_are_independent_and_alert_once_at_the_threshold() {
        let mut errors = Errors::default();
        let start = Instant::now();
        let later = start + Duration::from_secs(30);
        let publish = StatusCode::BAD_GATEWAY;
        let auth = StatusCode::UNAUTHORIZED;
        assert_eq!(errors.record("auth", publish, start), None);
        assert_eq!(errors.record("publish", auth, start), None);
        for _ in 0..9 {
            assert_eq!(errors.record("auth", auth, start), None);
        }
        assert_eq!(errors.record("publish", publish, later), None);
        assert_eq!(
            errors.record("auth", StatusCode::FORBIDDEN, later),
            Some(("auth_http_errors", 10))
        );
        assert_eq!(errors.record("auth", auth, later), None);
        assert_eq!(errors.record("publish", publish, later), None);
        // The auth window expires first. Publishing still has two errors.
        assert_eq!(errors.record("auth", auth, start + WINDOW), None);
        assert_eq!(
            errors.record("publish", publish, start + WINDOW),
            Some(("publish_http_errors", 3))
        );
        assert_eq!(errors.record("publish", publish, start + WINDOW), None);
        for _ in 0..2 {
            assert_eq!(errors.record("publish", publish, later + WINDOW), None);
        }
        assert_eq!(
            errors.record("publish", publish, later + WINDOW),
            Some(("publish_http_errors", 3))
        );
    }

    #[test]
    fn selects_platform_operations_without_logging_ordinary_reads() {
        for route in ["/admin/users", "/admin/permissions/cell", "/admin/mfa-reset"] {
            assert_eq!(category(&Method::POST, route), Some("admin"));
        }
        for route in ["/auth/login", "/auth/mfa", "/account/password", "/token", "/authorize"] {
            assert_eq!(category(&Method::POST, route), Some("auth"));
        }
        assert_eq!(category(&Method::POST, "/deploy/{app}"), Some("publish"));
        assert_eq!(category(&Method::POST, "/settings"), Some("settings"));
        for route in [
            "/auth/login",
            "/admin/accounts/{email}",
            "/upload/{ticket}",
            "/p/{*slug}",
            "/healthz",
        ] {
            assert_eq!(category(&Method::GET, route), None);
        }
        assert_eq!(category(&Method::POST, "/p/{*slug}"), None);
    }

    #[tokio::test]
    async fn response_events_use_only_templates_and_http_metadata() {
        let mut log = tempfile::tempfile().unwrap();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .without_time()
            .with_writer(log.try_clone().unwrap())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let app = Router::new()
            .route("/admin/mfa-reset", post(|| async { StatusCode::FORBIDDEN }))
            .route("/auth/callback/{provider}", get(|| async { StatusCode::SEE_OTHER }))
            .route("/upload/{ticket}/{*sub}", put(|body: String| async move { body }))
            .layer(middleware::from_fn(log_response));
        for (method, uri, status) in [
            ("POST", "/admin/mfa-reset", StatusCode::FORBIDDEN),
            (
                "GET",
                "/auth/callback/private-provider?code=private-query",
                StatusCode::SEE_OTHER,
            ),
            ("PUT", "/upload/private-ticket/private-file", StatusCode::OK),
            ("POST", "/private-unmatched", StatusCode::NOT_FOUND),
        ] {
            let request = Request::builder()
                .method(method)
                .uri(uri)
                .header("authorization", "Bearer private-header")
                .body(Body::from("private-body"))
                .unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), status);
            if method == "PUT" {
                assert_eq!(
                    axum::body::to_bytes(response.into_body(), 64).await.unwrap(),
                    "private-body"
                );
            }
        }
        log.rewind().unwrap();
        let mut text = String::new();
        log.read_to_string(&mut text).unwrap();
        assert!(!text.contains("private-"));
        let warnings: Vec<_> = text
            .lines()
            .filter(|line| line.contains("WARN toolsite::audit"))
            .collect();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("privileged_admin_request"));
        assert!(warnings[0].contains("route=/admin/mfa-reset status=403"));
        let events: Vec<_> = text
            .lines()
            .filter(|line| line.contains("INFO toolsite::audit"))
            .collect();
        assert_eq!(events.len(), 3);
        assert!(events[0].contains("category=admin route=/admin/mfa-reset method=POST status=403"));
        assert!(events[1].contains("category=auth route=/auth/callback/{provider} method=GET status=303"));
        assert!(events[2].contains("category=publish route=/upload/{ticket}/{*sub} method=PUT status=200"));
    }
}
