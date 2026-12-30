//! Local role and placement contract. scripts/test-workers.sh additionally
//! boots separate processes against real PostgreSQL services and a bucket.
use std::sync::Arc;
use toolsite::{
    Config, build_router,
    content::catalog,
    platform::{
        manifest, schedule,
        workers::{Role, validate_pool},
    },
    runtime::wasm::Runtime,
    state::{Backend, Stores, runners::Runner},
};

fn site(role: Role) -> (tempfile::TempDir, Config) {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = Config::local(tmp.path().to_owned(), "test-token");
    let runner = Arc::new(Runner::new(role.labels(), "default", None, 8081));
    config.stores = Stores::new(
        Backend::Files,
        Some(runner),
        Some("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="),
    )
    .unwrap();
    (tmp, config)
}

#[test]
fn explicit_roles_and_pool_labels() {
    for (text, role) in [
        ("all", Role::All),
        ("control", Role::Control),
        ("edge", Role::Edge),
        ("control,edge", Role::ControlEdge),
        ("worker", Role::Worker),
        ("http", Role::Http),
    ] {
        assert_eq!(Role::parse(text).unwrap(), role);
        let (_tmp, config) = site(role);
        assert_eq!(config.stores.role, role);
        assert_eq!(config.stores.sqlite_refusal().is_some(), role != Role::All);
    }
    assert!(Role::parse("workers").is_err());
    for invalid in ["", "west-", "-west", "UPPER", "two words", "a/b", &"x".repeat(64)] {
        assert!(validate_pool(invalid).is_err());
    }
    assert!(validate_pool("reports-us-1").is_ok());
    assert!(validate_pool(&"x".repeat(63)).is_ok());
}

#[tokio::test]
async fn a_named_pool_survives_an_unrelated_edit_and_can_be_reset() {
    let (_tmp, config) = site(Role::Control);
    let apply = |text| manifest::apply(&config, "orders", text);
    apply("[runtime]\npool='reports'").await.unwrap();
    apply("spa=true").await.unwrap();
    assert!(apply("[runtime]\npool='not valid'").await.is_err());
    apply("[[socket]]\npath='/events'").await.unwrap();
    assert_eq!(
        catalog::meta(&config, "orders").await.worker_pool.as_deref(),
        Some("reports")
    );
    apply("[runtime]\npool='default'\n[[socket]]\npath='/events'")
        .await
        .unwrap();
    let meta = catalog::meta(&config, "orders").await;
    assert_eq!(meta.worker_pool.as_deref(), Some("default"));
    assert_eq!(meta.sockets, ["/events"]);
}

#[tokio::test]
async fn http_rejects_persistent_features_before_writing_metadata() {
    let (_tmp, config) = site(Role::Http);
    for text in [
        "[database]\nengine='sqlite'",
        "[resident]\nenabled=true",
        "[[job]]\nname='sync'\nschedule='0 0 * * * *'\npath='/api/sync'",
    ] {
        assert!(
            manifest::apply(&config, "orders", &format!("spa=true\n{text}"))
                .await
                .is_err()
        );
        assert!(!catalog::meta(&config, "orders").await.spa);
    }
    assert!(
        schedule::set_job(&config, "orders", "sync", "0 0 * * * *", "/api/sync")
            .await
            .is_err()
    );
    assert!(schedule::jobs(&config, "orders").await.is_empty());
}

#[tokio::test]
async fn only_health_is_public_on_a_worker() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let (_tmp, config) = site(Role::Worker);
    let app = build_router(Arc::new(config), Runtime::new().unwrap());
    for (path, status) in [
        ("/healthz", 200),
        ("/", 404),
        ("/p/orders/", 404),
        ("/mcp", 404),
        ("/_toolsite/job/orders/sync", 404),
    ] {
        let req = Request::get(path)
            .header("host", "localhost")
            .body(Body::empty())
            .unwrap();
        assert_eq!(app.clone().oneshot(req).await.unwrap().status(), status, "{path}");
    }
}
