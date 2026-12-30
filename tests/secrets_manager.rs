//! Exercise the browser-only secrets manager through the real app router.

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use std::sync::Arc;
use toolsite::{
    Config,
    accounts::users::{self, Scope},
    build_router,
    content::{catalog, store},
    platform::secrets,
    runtime::wasm::Runtime,
};
use tower::ServiceExt;

mod common;

const URL: &str = "/admin/apps/ledger/secrets";
const OWNER: &str = "manager@example.com";
const BASE: &str = "https://tools.example.com";

struct Site {
    _dir: tempfile::TempDir,
    config: Arc<Config>,
    router: Router,
    cookie: String,
    token: String,
    revision: String,
}

async fn send(router: &Router, req: Request<Body>, status: StatusCode) -> String {
    let response = router.clone().oneshot(req).await.unwrap();
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(response.headers()["referrer-policy"], "no-referrer");
    let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn attribute(page: &str, name: &str) -> String {
    page.split_once(&format!(r#"data-{name}=""#))
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .into()
}

impl Site {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let config = Arc::new(Config {
            base_url: Some(BASE.into()),
            ..Config::local(dir.path().to_path_buf(), "test-publish-token")
        });
        store::create_folder(&config, "", "finance").await.unwrap();
        common::publish(&config, "ledger/index.html", "Finance");
        common::publish(&config, "other/index.html", "Other");
        catalog::update_meta(&config, "ledger", |meta| {
            meta.project = Some("finance".into());
            Ok(())
        })
        .await
        .unwrap();
        let user = users::sign_up(&config, OWNER, "correct horse battery").unwrap();
        users::grant_scope(&config, OWNER, "finance", Scope::Admin, None).unwrap();
        let session = users::start_session(&config, &user.id).unwrap();
        let cookie = users::set_cookie_header(&config, &session)
            .split(';')
            .next()
            .unwrap()
            .to_string();
        secrets::set(&config, "ledger", "PAYMENTS", Some("private value"))
            .await
            .unwrap();
        let router = build_router(config.clone(), Runtime::new().unwrap());
        let get = Request::builder()
            .uri(URL)
            .header("cookie", &cookie)
            .body(Body::empty())
            .unwrap();
        let page = send(&router, get, StatusCode::OK).await;
        assert!(page.contains("PAYMENTS"));
        assert!(!page.contains("private value"));
        Self {
            _dir: dir,
            config,
            router,
            cookie,
            token: attribute(&page, "token"),
            revision: attribute(&page, "revision"),
        }
    }

    fn request(&self, data: impl Into<Body>) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri(URL)
            .header("cookie", &self.cookie)
            .header("origin", BASE)
            .header("content-type", "application/json")
            .header("x-toolsite-form", &self.token)
            .body(data.into())
            .unwrap()
    }

    async fn post(&self, data: Value, status: StatusCode) -> Value {
        let result = send(&self.router, self.request(data.to_string()), status).await;
        serde_json::from_str(&result).unwrap()
    }
}

#[tokio::test]
async fn bulk_updates_are_sealed_and_only_a_reveal_returns_values() {
    let site = Site::new().await;
    let result = site
        .post(
            json!({"action":"save", "revision":site.revision,
                "changes":{"PAYMENTS":"changed value", "SECOND":"two\nlines", "BLANK":""}
            }),
            StatusCode::OK,
        )
        .await;
    assert_eq!(result["names"], json!(["BLANK", "PAYMENTS", "SECOND"]));
    assert!(result.get("values").is_none());
    assert!(!result.to_string().contains("changed value"));
    let raw = std::fs::read_to_string(site.config.data_dir.join("ledger.secrets")).unwrap();
    assert!(!raw.contains("changed value"));
    assert_eq!(
        secrets::get(&site.config, "ledger", "SECOND").await.as_deref(),
        Some("two\nlines")
    );
    let revision = &result["revision"];
    let one = site
        .post(
            json!({"action":"reveal", "revision":revision, "name":"PAYMENTS"}),
            StatusCode::OK,
        )
        .await;
    assert_eq!(one["values"], json!({"PAYMENTS":"changed value"}));
    let all = site
        .post(json!({"action":"reveal_all","revision":revision}), StatusCode::OK)
        .await;
    assert_eq!(
        all["values"],
        json!({"PAYMENTS":"changed value","SECOND":"two\nlines","BLANK":""})
    );
    let saved = site
        .post(
            json!({"action":"save","revision":revision,"changes":{"SECOND":null}}),
            StatusCode::OK,
        )
        .await;
    assert_eq!(saved["names"], json!(["BLANK", "PAYMENTS"]));
}

#[tokio::test]
async fn invalid_or_stale_edits_change_nothing() {
    let site = Site::new().await;
    for changes in [
        r#"{"PAYMENTS":"new","bad key":"oops"}"#,
        r#"{"PAYMENTS":"new","PAYMENTS":null}"#,
        r#"{"PAYMENTS":null,"MISSING":null}"#,
        r#"{"PAYMENTS":123}"#,
    ] {
        let body = format!(
            r#"{{"action":"save","revision":"{}","changes":{changes}}}"#,
            site.revision
        );
        let error = send(&site.router, site.request(body), StatusCode::BAD_REQUEST).await;
        assert!(!error.contains("oops"));
    }
    site.post(
        json!({"action":"reveal","revision":site.revision}),
        StatusCode::BAD_REQUEST,
    )
    .await;
    let too_large = site.request("x".repeat(1024 * 1024 + 1));
    send(&site.router, too_large, StatusCode::PAYLOAD_TOO_LARGE).await;
    secrets::set(&site.config, "ledger", "CONCURRENT", Some("outside"))
        .await
        .unwrap();
    site.post(
        json!({"action":"save","revision":site.revision,"changes":{"PAYMENTS":null}}),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(
        secrets::get(&site.config, "ledger", "PAYMENTS").await.as_deref(),
        Some("private value")
    );
    assert_eq!(
        secrets::get(&site.config, "ledger", "CONCURRENT").await.as_deref(),
        Some("outside")
    );
}

#[tokio::test]
async fn each_action_requires_the_current_manager_session_form_token_and_site_origin() {
    let site = Site::new().await;
    let body = json!({"action":"reveal_all","revision":site.revision});
    let request = || site.request(body.to_string());
    let mut no_cookie = request();
    no_cookie.headers_mut().remove("cookie");
    no_cookie
        .headers_mut()
        .insert("authorization", "Bearer test-publish-token".parse().unwrap());
    let mut no_token = request();
    no_token.headers_mut().remove("x-toolsite-form");
    let mut other_origin = request();
    other_origin
        .headers_mut()
        .insert("origin", "https://app.example.com".parse().unwrap());
    let mut other_app = request();
    *other_app.uri_mut() = "/admin/apps/other/secrets".parse().unwrap();
    for req in [no_cookie, no_token, other_origin, other_app] {
        let error = send(&site.router, req, StatusCode::FORBIDDEN).await;
        assert!(!error.contains("private value"));
    }
    users::grant_scope(&site.config, OWNER, "finance", Scope::Editor, None).unwrap();
    let page = Request::builder()
        .uri(URL)
        .header("cookie", &site.cookie)
        .body(Body::empty())
        .unwrap();
    send(&site.router, page, StatusCode::FORBIDDEN).await;
    site.post(body, StatusCode::FORBIDDEN).await;
    site.post(
        json!({"action":"save","revision":site.revision,"changes":{"PAYMENTS":null}}),
        StatusCode::FORBIDDEN,
    )
    .await;
    assert_eq!(
        secrets::get(&site.config, "ledger", "PAYMENTS").await.as_deref(),
        Some("private value")
    );
}

#[tokio::test]
async fn malformed_storage_is_never_treated_as_empty() {
    let site = Site::new().await;
    let path = site.config.data_dir.join("ledger.secrets");
    std::fs::write(&path, "damaged").unwrap();
    site.post(
        json!({"action":"save","revision":site.revision,"changes":{"KEY":"one"}}),
        StatusCode::SERVICE_UNAVAILABLE,
    )
    .await;
    let page = Request::builder()
        .uri(URL)
        .header("cookie", &site.cookie)
        .body(Body::empty())
        .unwrap();
    send(&site.router, page, StatusCode::SERVICE_UNAVAILABLE).await;
    assert_eq!(std::fs::read_to_string(path).unwrap(), "damaged");
}
