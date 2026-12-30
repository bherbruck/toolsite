use super::{ENDPOINT, LOG_BYTES, TIMEOUT, archive, log_tail};
use crate::{
    config::Config,
    content::{
        files,
        slug::{random_token, valid_segment},
    },
    platform::{
        deploy,
        upload::{self, MAX_UPLOAD_BYTES, SourceMeta, UploadKind},
    },
    runtime::wasm::Runtime,
    state::{
        Backend,
        leases::{Lease, Taken},
        placement::Role,
    },
};
use anyhow::{Context, Result, bail, ensure};
use axum::{
    body::Bytes,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};
use tokio::{fs, sync::Semaphore};

const QUEUE: usize = 5;
static SERIAL: Semaphore = Semaphore::const_new(1);

pub(crate) enum Origin {
    Publisher(Option<String>),
    Deploy(String),
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Record {
    pub id: String,
    pub app: String,
    status: String,
    submitted: i64,
    started: Option<i64>,
    finished: Option<i64>,
    log: String,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

async fn save(config: &Config, record: &Record) -> Result<()> {
    let json = serde_json::to_string(record)?;
    if let Backend::Postgres(pg) = &config.stores.backend {
        let db = pg.pool.get().await?;
        db.execute(
            "INSERT INTO state.builds (id,app,submitted,record) VALUES ($1,$2,$3,$4)
            ON CONFLICT (id) DO UPDATE SET record=EXCLUDED.record",
            &[&record.id, &record.app, &record.submitted, &json],
        )
        .await?;
    } else {
        let dir = config.data_dir.join(".site/builds");
        fs::create_dir_all(&dir).await?;
        let tmp = dir.join(format!("{}.tmp", record.id));
        fs::write(&tmp, &json).await?;
        fs::rename(&tmp, dir.join(format!("{}.json", record.id))).await?;
        // Keep an index so a status request needn't enumerate every site's builds.
        let tmp = dir.join(format!("{}.latest.tmp", record.id));
        fs::write(&tmp, &record.id).await?;
        fs::rename(&tmp, dir.join(format!("{}.latest", record.app))).await?;
    }
    Ok(())
}

pub(crate) async fn lookup(config: &Config, app: Option<&str>, id: Option<&str>) -> Result<Record> {
    ensure!(
        matches!((app, id), (Some(_), None) | (None, Some(_))),
        "pass one app or build id"
    );
    let key = app.or(id).unwrap();
    ensure!(valid_segment(key), "invalid app or build id");
    let json: String = if let Backend::Postgres(pg) = &config.stores.backend {
        let db = pg.pool.get().await?;
        let sql = if id.is_some() {
            "SELECT record FROM state.builds WHERE id=$1"
        } else {
            "SELECT record FROM state.builds WHERE app=$1 ORDER BY submitted DESC,id DESC LIMIT 1"
        };
        db.query_one(sql, &[&key]).await?.get(0)
    } else {
        let dir = config.data_dir.join(".site/builds");
        let id = match id {
            Some(id) => id.to_owned(),
            None => fs::read_to_string(dir.join(format!("{key}.latest"))).await?,
        };
        ensure!(valid_segment(&id), "invalid id");
        fs::read_to_string(dir.join(format!("{id}.json"))).await?
    };
    let mut record: Record = serde_json::from_str(&json)?;
    if record.finished.is_none() && now() - record.submitted > LEASE.as_millis() as i64 {
        record.status = "interrupted".into();
    }
    Ok(record)
}

const LEASE: Duration = Duration::from_secs((QUEUE as u64 + 1) * 660);

pub(crate) struct Reservation {
    config: Arc<Config>,
    runtime: Arc<Runtime>,
    app: String,
    origin: Origin,
    lease: Option<Lease>,
}

// An upload that fails before queueing must leave the app available to retry.
impl Drop for Reservation {
    fn drop(&mut self) {
        if let Some(lease) = self.lease.take() {
            let leases = self.config.stores.leases.clone();
            tokio::spawn(async move {
                let _ = leases.release(&lease).await;
            });
        }
    }
}

pub(crate) async fn reserve(
    config: &Arc<Config>,
    runtime: &Arc<Runtime>,
    app: &str,
    origin: Origin,
) -> Result<Reservation> {
    ensure!(valid_segment(app), "build the app at its root");
    ensure!(
        matches!(
            config.stores.role,
            Role::All | Role::Control | Role::ControlEdge
        ) && ENDPOINT.get().is_some(),
        "No builder here. Run toolsite deploy from the project directory."
    );
    let lease = match config
        .stores
        .leases
        .acquire(&format!("build/{app}"), Some(("builds", QUEUE)), LEASE)
        .await
        .map_err(|_| anyhow::anyhow!("build queue unavailable"))?
    {
        Taken::Lease(lease) => lease,
        Taken::Held => bail!("a build is already queued for {app}"),
        Taken::Full(_) => bail!("build queue is full, retry later"),
    };
    Ok(Reservation {
        config: config.clone(),
        runtime: runtime.clone(),
        app: app.into(),
        origin,
        lease: Some(lease),
    })
}

impl Reservation {
    pub(crate) async fn submit(self, source: Bytes, meta: SourceMeta) -> Response {
        let mut record = Record {
            app: self.app.clone(),
            id: random_token(24),
            status: "queued".into(),
            submitted: now(),
            started: None,
            finished: None,
            log: String::new(),
        };
        if save(&self.config, &record).await.is_err() {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                "could not save build
",
            )
                .into_response();
        }
        let message = format!(
            "Build {} queued for {}. Call build_status with this id.\n",
            record.id, self.app
        );
        tokio::spawn(async move {
            let _permit = SERIAL.acquire().await.expect("builder queue stays open");
            record.status = "building".into();
            record.started = Some(now());
            let result = match save(&self.config, &record).await {
                Ok(()) => self.execute(source, meta, &mut record).await,
                Err(_) => Err(anyhow::anyhow!("could not update build status")),
            };
            record.finished = Some(now());
            record.status = match result {
                Ok(()) => "published",
                Err(e) => {
                    record.log = log_tail(
                        &format!("{}\n{e:#}", record.log),
                        &ENDPOINT.get().unwrap().token,
                    );
                    "failed"
                }
            }
            .into();
            if let Err(e) = save(&self.config, &record).await {
                tracing::warn!(error=%e,app=%self.app,"could not save finished build");
            }
        });
        (StatusCode::ACCEPTED, message).into_response()
    }

    async fn verify(&self, source: &[u8]) -> Result<()> {
        let valid = match &self.origin {
            Origin::Publisher(Some(user)) => {
                upload::check_publish_scope(&self.config, user, &self.app, None)
                    .await
                    .is_ok()
            }
            Origin::Publisher(None) => true,
            Origin::Deploy(id) => deploy::list(&self.config, &self.app)
                .await
                .iter()
                .any(|token| token.id == *id),
        };
        ensure!(valid, "publisher no longer has access");
        ensure!(
            files::read(&self.config, &format!("{}.source", self.app))
                .await
                .as_deref()
                == Some(source),
            "stored source changed while building, rebuild the current source"
        );
        ensure!(
            self.config
                .stores
                .leases
                .renew(self.lease.as_ref().unwrap(), LEASE)
                .await
                .unwrap_or(false),
            "build reservation expired"
        );
        Ok(())
    }

    async fn execute(&self, source: Bytes, meta: SourceMeta, record: &mut Record) -> Result<()> {
        let endpoint = ENDPOINT.get().context("builder unavailable")?;
        self.verify(&source).await?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .connect_timeout(Duration::from_secs(10))
            .build()?;
        let mut response = client
            .post(format!("{}/build", endpoint.url))
            .bearer_auth(&endpoint.token)
            .header("x-toolsite-app", &self.app)
            .body(source.clone())
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("builder unavailable or timed out"))?;
        let success = response.status().is_success();
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                body.len() + chunk.len() <= if success { MAX_UPLOAD_BYTES } else { LOG_BYTES },
                "builder response too large"
            );
            body.extend_from_slice(&chunk);
        }
        if !success {
            bail!(
                "builder rejected source: {}",
                String::from_utf8_lossy(&body)
            );
        }
        let runtime = self.runtime.clone();
        let input = source.clone();
        let (stages, log) =
            tokio::task::spawn_blocking(move || stages(&runtime, &input, &body)).await??;
        record.log = log_tail(&log, &endpoint.token);
        for (kind, bytes) in stages {
            self.verify(&source).await?;
            let response = upload::store_for_slug(
                &self.config,
                &self.runtime,
                self.app.clone(),
                kind,
                bytes,
                meta.clone(),
            )
            .await;
            if !response.status().is_success() {
                let reason = axum::body::to_bytes(response.into_body(), LOG_BYTES)
                    .await
                    .unwrap_or_default();
                bail!("publish failed: {}", String::from_utf8_lossy(&reason));
            }
        }
        Ok(())
    }
}

// Validate the entire builder response before the first write. In particular
// do not allow a bad handler to take a working front end down with it.
fn stages(
    runtime: &Runtime,
    source: &[u8],
    body: &[u8],
) -> Result<(Vec<(UploadKind, Bytes)>, String)> {
    let mut files = archive::unpack(body, false)?;
    let log = String::from_utf8_lossy(&files.remove("build.log").unwrap_or_default()).into_owned();
    ensure!(log.len() <= LOG_BYTES, "build log too large");
    let handler = files.remove("handler.wasm");
    if let Some(bytes) = &handler {
        runtime.validate(bytes)?;
    }
    let mut input = archive::unpack(source, true)?;
    let mut stages = Vec::new();
    let mut spa = false;
    if let Some(manifest) = input.remove("toolsite.toml") {
        let parsed: crate::platform::manifest::Manifest =
            toml::from_str(std::str::from_utf8(&manifest)?)?;
        spa = parsed.spa.unwrap_or(false);
        stages.push((UploadKind::Manifest, Bytes::from(manifest)));
    }
    let migrations: Vec<_> = input
        .into_iter()
        .filter(|(name, _)| name.starts_with("migrations/") && name.ends_with(".sql"))
        .collect();
    if !migrations.is_empty() {
        stages.push((UploadKind::Migrations, archive::pack(migrations)?.into()));
    }
    if let Some(wasm) = handler {
        stages.push((UploadKind::Handler, wasm.into()));
    }
    ensure!(
        files.contains_key("dist/index.html"),
        "builder did not produce dist/index.html"
    );
    let bundle = archive::pack(
        files
            .into_iter()
            .map(|(name, body)| (name[5..].to_string(), body)),
    )?;
    crate::content::bundle::bundle_entry_paths(&bundle).map_err(anyhow::Error::msg)?;
    stages.push((UploadKind::Bundle { spa }, bundle.into()));
    Ok((stages, log))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::bundle::forged::tarball;

    #[test]
    fn validates_all_outputs_and_uses_manifest_only_from_source() {
        let runtime = Runtime::new().unwrap();
        let source = tarball(&[
            ("toolsite.toml", "spa = true"),
            ("migrations/001.sql", "select 1"),
        ]);
        let good = ("dist/index.html", "page");
        for bad in [
            "dist/../bad",
            "/dist/bad",
            "dist/link@",
            "toolsite.toml",
            "migrations/001.sql",
            "handler.wasm",
            "dist/index.html",
        ] {
            let body = tarball(&[good, (bad, "unexpected")]);
            assert!(stages(&runtime, &source, &body).is_err(), "{bad}");
        }
        let (parts, log) =
            stages(&runtime, &source, &tarball(&[good, ("build.log", "ok")])).unwrap();
        assert!(matches!(parts[0].0, UploadKind::Manifest));
        assert!(matches!(parts[1].0, UploadKind::Migrations));
        assert!(matches!(parts[2].0, UploadKind::Bundle { spa: true }));
        assert_eq!(log, "ok");
    }

    #[test]
    fn secret_files_and_too_many_entries_are_rejected() {
        for name in [
            ".git/config",
            ".env",
            "nested/.env.local",
            "../app.txt",
            "link@",
        ] {
            assert!(
                archive::unpack(&tarball(&[(name, "")]), true).is_err(),
                "{name}"
            );
        }
        let big = archive::pack(
            (0..=crate::content::bundle::MAX_BUNDLE_ENTRIES).map(|i| (format!("dist/{i}"), vec![])),
        )
        .unwrap();
        assert!(archive::unpack(&big, false).is_err());
        let tail = log_tail(&format!("{}token", "é".repeat(LOG_BYTES)), "token");
        assert!(tail.len() <= LOG_BYTES && tail.ends_with("[redacted]"));
    }
}
