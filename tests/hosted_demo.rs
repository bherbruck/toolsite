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
