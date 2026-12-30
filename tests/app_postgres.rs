//! Exercise manifest selection, migrations and scoped queries through the same
//! runtime API used by apps. scripts/test-postgres.sh supplies a disposable
//! PostgreSQL server. Keep the apps in their own database, separate from state.

use serde_json::json;
use std::sync::Arc;
use toolsite::{
    Config,
    content::{catalog, slug::random_token},
    platform::manifest,
    runtime::{
        apppg::provision::Provisioner,
        db::{self, Identity, Scope, Statement},
        migrate,
    },
};

const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
const DATABASE: &str = "[database]\nengine = \"postgres\"\n";
const ACCESS: &str = r#"
[access]
views = ["summaries"]

[[access.table]]
table = "notes"
where = "owner_id = current_user()"
owner = "owner_id"
write = true
"#;

const INITIAL: &str = "
    CREATE TABLE notes (id bigserial PRIMARY KEY, owner_id text NOT NULL, body text NOT NULL UNIQUE);
    CREATE TABLE settings (label text);
    CREATE VIEW summaries AS SELECT body FROM notes;
";

fn user(name: &str) -> Identity {
    Identity {
        user_id: name.into(),
        email: format!("{name}@example.org"),
        role: Some("member".into()),
    }
}

fn statement(body: &str) -> Statement {
    Statement {
        sql: "INSERT INTO my_notes (body) VALUES (?1)".into(),
        params: vec![json!(body)],
    }
}

fn migrate_app(config: &Config, app: &str) {
    migrate::store(config, app, vec![("001_initial.sql".into(), INITIAL.into())]).unwrap();
    let (version, steps, _) = migrate::apply(config, app).unwrap();
    assert_eq!((version, steps), (1, 1));
    let (version, steps, _) = migrate::apply(config, app).unwrap();
    assert_eq!((version, steps), (1, 0));
}

fn exercise_scope(config: &Config, scope: &Scope) {
    let alice = user("alice");
    let bob = user("bob");
    let run = |who: Option<&Identity>, sql: &str| db::run_scoped(config, "pad", who, scope, sql, &[]);
    let inserted = db::run_scoped(
        config,
        "pad",
        Some(&alice),
        scope,
        "INSERT INTO my_notes (body) VALUES (?1) RETURNING id, owner_id, body",
        &[json!("draft")],
    )
    .unwrap();
    assert_eq!(inserted.rows, vec![vec![json!(1), json!("alice"), json!("draft")]]);
    run(
        Some(&bob),
        "INSERT INTO my_notes (body,owner_id) VALUES ('review', NULL)",
    )
    .unwrap();
    assert_eq!(
        run(
            Some(&bob),
            "SELECT owner_id, current_email(), current_role() FROM my_notes"
        )
        .unwrap()
        .rows,
        vec![vec![json!("bob"), json!("bob@example.org"), json!("member")]],
    );
    assert_eq!(
        run(Some(&alice), "SELECT body FROM summaries").unwrap().rows,
        vec![vec![json!("draft")]],
    );
    assert!(run(None, "SELECT * FROM my_notes").unwrap().rows.is_empty());
    assert!(run(Some(&alice), "SELECT * FROM settings").is_err());
    assert!(run(Some(&alice), "UPDATE my_notes SET owner_id = 'bob'").is_err());
    assert_eq!(
        run(Some(&alice), "DELETE FROM my_notes WHERE body = 'review'")
            .unwrap()
            .rows_affected,
        0
    );

    // A duplicate in the second statement rolls the entire batch back.
    let batch = |items: &[Statement]| db::batch_scoped_until(config, "pad", Some(&alice), scope, items, None);
    assert!(batch(&[statement("third"), statement("draft")]).is_err());
    assert_eq!(batch(&[statement("third"), statement("fourth")]).unwrap(), vec![1, 1]);
    assert_eq!(
        db::run(config, "pad", "SELECT count(*) FROM notes", &[]).unwrap().rows,
        vec![vec![json!(4)]],
    );
}

async fn exercise_wasm(config: &Config) {
    use toolsite::runtime::wasm::{Guards, Request, Runtime, User};
    let site = Arc::new(config.clone_for_task());
    tokio::task::spawn_blocking(move || {
        let runtime = Runtime::new().unwrap();
        let call = |path: &str, who: &str, sql: &str, body: &str| {
            let request = Request {
                method: "GET".into(),
                path: path.into(),
                query: url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("q", sql)
                    .finish(),
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
            };
            let user = User {
                id: who.into(),
                email: format!("{who}@example.org"),
            };
            let response = runtime
                .handle(
                    site.clone(),
                    "pad",
                    include_bytes!("fixtures/handler.wasm"),
                    Some(user),
                    request,
                    Guards::default(),
                )
                .unwrap();
            let text = String::from_utf8(response.body).unwrap();
            assert_eq!(response.status, 200, "{text}");
            text
        };
        assert_eq!(call("/count", "alice", "", ""), "1");
        assert_eq!(call("/batch", "alice", "", "insert into hits values (?)\ti:1"), "ok:1");
        assert_eq!(call("/count", "bob", "", ""), "3");
        assert_eq!(call("/scoped-count", "alice", "select * from my_notes", ""), "3:false");
        assert_eq!(call("/scoped-count", "bob", "select * from my_notes", ""), "1:false");
        assert_eq!(
            call("/batch-scoped", "bob", "", "update my_notes set body = body"),
            "ok:1"
        );
    })
    .await
    .unwrap();
}

async fn evolve(config: &Config) {
    let files = |next: &str| {
        vec![
            ("001_initial.sql".into(), INITIAL.into()),
            ("002_color.sql".into(), next.to_string()),
        ]
    };
    // A rejected step must roll back both the new column and the version.
    migrate::store(
        config,
        "pad",
        files("ALTER TABLE notes ADD COLUMN color text; SELECT nonexistent_column FROM notes"),
    )
    .unwrap();
    assert!(migrate::apply(config, "pad").is_err());
    migrate::store(
        config,
        "pad",
        files("ALTER TABLE notes ADD COLUMN color text DEFAULT 'blue'"),
    )
    .unwrap();
    let (version, steps, _) = migrate::apply(config, "pad").unwrap();
    assert_eq!((version, steps), (2, 1));
    // A successfully applied file is immutable. Keep the original history
    // available after checking both a rewrite and a removed migration.
    let applied = migrate::stored(config, "pad");
    migrate::store(config, "pad", files("ALTER TABLE notes ADD COLUMN color integer")).unwrap();
    assert!(migrate::apply(config, "pad").is_err());
    migrate::store(config, "pad", applied[..1].to_vec()).unwrap();
    assert!(migrate::apply(config, "pad").is_err());
    migrate::store(config, "pad", applied).unwrap();
    let columns = db::describe_views(config, "pad", &["my_notes".to_string()]);
    assert_eq!(columns[0].1, vec!["id", "owner_id", "body", "color"]);

    let read_only = ACCESS.replace("write = true", "write = false");
    manifest::apply(config, "pad", &read_only).await.unwrap();
    let scope = Scope::of(&catalog::meta(config, "pad").await);
    let bob = user("bob");
    let run = |sql: &str| db::run_scoped(config, "pad", Some(&bob), &scope, sql, &[]);
    // A failed policy replacement must leave the previous grants and row
    // predicate intact, even after the regeneration has started.
    let invalid = ACCESS.replace("owner_id = current_user()", "absent_column = current_user()");
    assert!(manifest::apply(config, "pad", &invalid).await.is_err());
    assert!(run("DELETE FROM my_notes").is_err());
    assert_eq!(
        run("SELECT color FROM my_notes").unwrap().rows,
        vec![vec![json!("blue")]]
    );
    manifest::apply(config, "pad", "[access]\nviews = []").await.unwrap();
    // Even a cached Scope cannot keep old database privileges alive.
    assert!(run("SELECT * FROM summaries").is_err());
    assert!(run("SELECT * FROM notes").is_err());
    assert_eq!(
        db::run(config, "pad", "SELECT * FROM notes", &[]).unwrap().rows.len(),
        4
    );
}

#[tokio::test]
async fn database_declarations_require_a_known_engine_and_explicit_server_configuration() {
    let directory = tempfile::tempdir().unwrap();
    let config = Config::local(directory.path().to_path_buf(), "test");
    for invalid in [
        "[database]",
        "[database]\nengine = 'other'",
        "[database]\nengine = 'postgres'\nid = 'foo'",
    ] {
        assert!(manifest::apply(&config, "pad", invalid).await.is_err());
    }
    assert!(
        manifest::apply(&config, "pad", DATABASE)
            .await
            .unwrap_err()
            .contains("TOOLSITE_APPS_DATABASE_URL")
    );
    assert!(catalog::meta(&config, "pad").await.postgres_id.is_none());
    assert!(!db::db_path(&config, "pad").unwrap().exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs TOOLSITE_TEST_DATABASE_URL; scripts/test-postgres.sh starts one"]
async fn postgres_app_storage_lifecycle() {
    let server = std::env::var("TOOLSITE_TEST_DATABASE_URL").unwrap();
    let (admin, connection) = tokio_postgres::connect(&server, tokio_postgres::NoTls).await.unwrap();
    tokio::spawn(connection);
    let name = format!("apps_{}", random_token(12));
    admin.batch_execute(&format!("CREATE DATABASE {name}")).await.unwrap();
    let mut url = url::Url::parse(&server).unwrap();
    url.set_path(&name);
    let directory = tempfile::tempdir().unwrap();
    let mut config = Config::local(directory.path().to_path_buf(), "test");
    for slug in ["pad", "other", "local"] {
        std::fs::create_dir_all(directory.path().join(slug)).unwrap();
        std::fs::write(directory.path().join(slug).join("index.html"), "<title>Test</title>").unwrap();
    }
    assert!(manifest::apply(&config, "pad", DATABASE).await.is_err());
    config.app_postgres = Some(Arc::new(Provisioner::new(url.as_str(), KEY).await.unwrap()));
    db::run(&config, "local", "CREATE TABLE local_data (id integer)", &[]).unwrap();
    assert!(manifest::apply(&config, "local", DATABASE).await.is_err());

    manifest::apply(&config, "pad", &format!("{DATABASE}{ACCESS}"))
        .await
        .unwrap();
    let meta = catalog::meta(&config, "pad").await;
    let id = meta.postgres_id.unwrap();
    assert!(meta.generated.is_empty());
    migrate_app(&config, "pad");
    let scope = Scope::of(&catalog::meta(&config, "pad").await);
    assert!(scope.writable.contains("my_notes"));
    exercise_scope(&config, &scope);
    exercise_wasm(&config).await;

    manifest::apply(&config, "other", DATABASE).await.unwrap();
    migrate_app(&config, "other");
    let other = catalog::meta(&config, "other").await.postgres_id.unwrap();
    assert_ne!(id, other);
    assert!(
        db::run(&config, "other", "SELECT * FROM notes", &[])
            .unwrap()
            .rows
            .is_empty()
    );
    assert!(
        manifest::apply(&config, "pad", "[database]\nengine = \"sqlite\"")
            .await
            .is_err()
    );

    // Recreate the provisioner to model a restart. The app must reopen the
    // original schema, including its data, using only persisted metadata.
    config.app_postgres = None;
    assert!(db::run(&config, "pad", "SELECT 1", &[]).is_err());
    assert!(!db::db_path(&config, "pad").unwrap().exists());
    config.app_postgres = Some(Arc::new(Provisioner::new(url.as_str(), KEY).await.unwrap()));
    manifest::apply(&config, "pad", DATABASE).await.unwrap();
    assert_eq!(
        catalog::meta(&config, "pad").await.postgres_id.as_deref(),
        Some(id.as_str())
    );
    evolve(&config).await;

    assert!(
        toolsite::platform::export::create(&config, "pad", "report")
            .await
            .is_err()
    );
    assert!(toolsite::platform::export::snapshot(&config, "pad").is_err());
    let provider = config.app_postgres.as_ref().unwrap();
    assert!(provider.app("missing").await.is_err());
    let read = db::run_until(&config, "pad", None, "SELECT id FROM notes ORDER BY id", &[], None, 2).unwrap();
    assert!(read.truncated);
    assert_eq!(read.rows.len(), 2);
    let mut roles = Vec::new();
    for identifier in [&id, &other] {
        let app = provider.app(identifier).await.unwrap();
        roles.extend([app.schema.clone(), app.scoped_role.clone()]);
    }
    drop(config);
    admin
        .batch_execute(&format!("DROP DATABASE {name} WITH (FORCE)"))
        .await
        .unwrap();
    for role in roles {
        assert!(role.starts_with("ts_app_") && role.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        admin.batch_execute(&format!("DROP ROLE {role}")).await.unwrap();
    }
}
