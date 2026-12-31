//! Run with TOOLSITE_DEMO=1. Never registers users outside the dedicated host.
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use std::sync::Arc;
use toolsite::{Config, build_router, runtime::wasm::Runtime};
use tower::ServiceExt;

#[tokio::test]
async fn hosted_signup_is_view_only() {
    let dir = tempfile::tempdir().unwrap();
    let host = "demo.toolsite.ai";
    let mut config = Config::local(dir.path().to_owned(), "");
    config.base_url = Some(format!("https://{host}"));
    config.default_gate = "authenticated".into();
    config.valid_tokens.clear();
    let cfg = Arc::new(config);
    let app = build_router(cfg.clone(), Runtime::new().unwrap());
    let send = |path: &str, body: &str, cookie: &str| {
        let req = Request::builder()
            .uri(path)
            .method(if body.is_empty() { "GET" } else { "POST" })
            .header("host", host)
            .header("origin", format!("https://{host}"))
            .header("cookie", cookie)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(body.to_owned()))
            .unwrap();
        app.clone().oneshot(req)
    };
    assert_eq!(
        send("/", "", "").await.unwrap().status(),
        StatusCode::SEE_OTHER
    );
    if std::env::var("TOOLSITE_DEMO").as_deref() != Ok("1") {
        assert_eq!(
            send("/auth/join", "", "").await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
        return;
    }
    let pass = "email=sample_61&password=only-a-test-pass";
    assert_eq!(
        send(
            "/auth/join",
            "email=user%40example.com&password=only-a-test-pass",
            ""
        )
        .await
        .unwrap()
        .status(),
        StatusCode::BAD_REQUEST
    );
    let created = send("/auth/join", pass, "").await.unwrap();
    assert_eq!(created.status(), StatusCode::SEE_OTHER);
    let cookie = created.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    assert_eq!(
        send("/", "", cookie).await.unwrap().status(),
        StatusCode::OK
    );
    assert_ne!(
        send("/admin/accounts", "", cookie).await.unwrap().status(),
        StatusCode::OK
    );
    let stored = cfg.clone();
    tokio::task::spawn_blocking(move || {
        use toolsite::accounts::users::*;
        let user = user_by_email(&stored, "sample_61@demo.invalid").unwrap();
        assert!(!user.is_admin);
        assert!(!holds_anywhere(&stored, &user, Scope::Editor));
    })
    .await
    .unwrap();
    assert_eq!(
        send("/auth/logout", "next=%2F", cookie)
            .await
            .unwrap()
            .status(),
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        send("/", "", cookie).await.unwrap().status(),
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        send("/auth/login", pass, "").await.unwrap().status(),
        StatusCode::SEE_OTHER
    );
}

#[tokio::test]
async fn demo_forms_support_native_posts_and_visible_retry_errors() {
    if std::env::var("TOOLSITE_DEMO").as_deref() != Ok("1") {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::local(dir.path().to_owned(), "");
    config.base_url = Some("https://demo.toolsite.ai".into());
    config.default_gate = "authenticated".into();
    config.valid_tokens.clear();
    let app = build_router(Arc::new(config), Runtime::new().unwrap());
    let send = |path: &str, origin: Option<&str>, body: &str| {
        let mut req = Request::builder()
            .uri(path)
            .method(if body.is_empty() { "GET" } else { "POST" })
            .header("host", "demo.toolsite.ai")
            .header("content-type", "application/x-www-form-urlencoded");
        if let Some(value) = origin {
            req = req.header("origin", value);
        }
        app.clone()
            .oneshot(req.body(Body::from(body.to_owned())).unwrap())
    };
    let join = send("/auth/join", None, "").await.unwrap();
    assert_eq!(join.headers()["referrer-policy"], "same-origin");
    assert_eq!(join.headers()["cache-control"], "no-store");
    let form = "email=sample_62&password=only-a-test-pass&next=%2Fp%2Frunway%2F";
    for origin in [None, Some("null"), Some("https://example.com")] {
        let blocked = send("/auth/join", origin, form).await.unwrap();
        assert_eq!(blocked.status(), StatusCode::FORBIDDEN);
        assert!(!blocked.headers().contains_key("set-cookie"));
        let body = axum::body::to_bytes(blocked.into_body(), 1_000_000)
            .await
            .unwrap();
        assert!(
            std::str::from_utf8(&body)
                .unwrap()
                .contains("couldn’t verify this request")
        );
    }
    let origin = Some("https://demo.toolsite.ai");
    let created = send("/auth/join", origin, form).await.unwrap();
    assert_eq!(created.status(), StatusCode::SEE_OTHER);
    assert_eq!(created.headers()["location"], "/p/runway/");
    let duplicate = send("/auth/join", origin, form).await.unwrap();
    assert_eq!(duplicate.status(), StatusCode::CONFLICT);
    assert_eq!(duplicate.headers()["referrer-policy"], "same-origin");

    let failed = send(
        "/auth/login",
        Some("null"),
        &form.replace("only-a-test-pass", "wrong-test-password"),
    )
    .await
    .unwrap();
    assert_eq!(failed.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(failed.headers()["referrer-policy"], "no-referrer");
    assert!(!failed.headers().contains_key("set-cookie"));
    let body = axum::body::to_bytes(failed.into_body(), 1_000_000)
        .await
        .unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains("role=\"alert\""));
    assert!(html.contains("Incorrect username or password."));
    assert!(html.contains("value=\"sample_62\""));
    assert!(html.contains("value=\"/p/runway/\""));
    assert!(!html.contains("wrong-test-password"));
}
