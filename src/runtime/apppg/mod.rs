//! PostgreSQL app storage. Only provisioning and identity binding use the
//! management connection. All app SQL runs as an app-specific login.
mod policy;
pub mod provision;
mod sql;

use super::{
    access::Regenerated,
    db::{self, Identity, Scope, Statement},
};
use crate::{
    config::Config,
    content::{catalog, store::PageMeta},
    state::wait_in_place,
};
use provision::{App, Provisioner};
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio_postgres::{Client, Transaction};

pub(crate) fn provider(config: &Config) -> Result<&Provisioner, String> {
    config
        .app_postgres
        .as_deref()
        .ok_or_else(|| "PostgreSQL app storage requires TOOLSITE_APPS_DATABASE_URL".to_string())
}

pub(super) fn route(config: &Config, app: &str) -> Result<Option<String>, String> {
    if !crate::content::slug::valid_slug(app) {
        return Err(format!("invalid app name '{app}'"));
    }
    Ok(catalog::of(config).meta_blocking(app)?.postgres_id)
}

fn error(e: tokio_postgres::Error) -> String {
    e.as_db_error()
        .map_or_else(|| e.to_string(), |e| e.message().to_owned())
}

async fn size(client: &Client, schema: &str) -> Result<i64, String> {
    let row = client
        .query_one(
            "SELECT coalesce(sum(pg_catalog.pg_total_relation_size(c.oid)),0)::bigint
         FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON c.relnamespace=n.oid
         WHERE n.nspname=$1 AND c.relkind IN ('r','m')",
            &[&schema],
        )
        .await
        .map_err(error)?;
    Ok(row.get(0))
}

// Close each login after the call. No temporary object, prepared statement,
// session setting or transaction may outlive its caller's identity.
fn session<T>(
    config: &Config,
    id: &str,
    identity: Option<&Identity>,
    scope: Option<&Scope>,
    deadline: Option<Instant>,
    work: impl AsyncFnOnce(&Transaction<'_>, &App) -> Result<T, String>,
) -> Result<T, String> {
    let provider = provider(config)?;
    if scope.is_some_and(|s| s.readable.is_empty() && s.writable.is_empty()) {
        return Err("not authorized: no database access declared".into());
    }
    let end = Instant::now()
        + if scope.is_some() {
            db::SCOPED_WALL_CLOCK
        } else {
            Duration::from_secs(60)
        };
    let end = deadline.map_or(end, |d| d.min(end));
    let timeout = || "PostgreSQL app operation timed out".to_string();
    wait_in_place(async {
        let (_permit, app, mut raw) = tokio::time::timeout_at(end.into(), async {
            let permit = provider.permit().await?;
            let app = provider.app(id).await?;
            let pool = if scope.is_some() {
                &app.scoped
            } else {
                &app.owner
            };
            let raw = pool
                .get()
                .await
                .map_err(|_| "cannot connect to app database".to_string())?;
            Ok::<_, String>((permit, app, deadpool_postgres::Object::take(raw)))
        })
        .await
        .map_err(|_| timeout())??;
        let client: &mut Client = &mut raw;
        let token = client.cancel_token();
        let result = tokio::time::timeout_at(end.into(), async {
            app.bind(client, identity).await?;
            let tx = client.transaction().await.map_err(error)?;
            let ms = end
                .saturating_duration_since(Instant::now())
                .as_millis()
                .max(1);
            tx.query_one(
                "SELECT pg_catalog.set_config('statement_timeout',$1,true),
                        pg_catalog.set_config('lock_timeout',$1,true)",
                &[&ms.to_string()],
            )
            .await
            .map_err(error)?;
            let limit = config.max_db_bytes;
            let before = if limit > 0 {
                size(tx.client(), &app.schema).await?
            } else {
                0
            };
            let value = work(&tx, &app).await?;
            if limit > 0 {
                let after = size(tx.client(), &app.schema).await?;
                if after > before && after as u64 > limit {
                    return Err("app exceeds database size limit".into());
                }
            }
            tx.commit().await.map_err(error)?;
            Ok(value)
        })
        .await;
        if result.is_err() {
            let _ = tokio::time::timeout(Duration::from_secs(2), app.cancel(token)).await;
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), app.unbind(client)).await;
        result.map_err(|_| timeout())?
    })
}

pub(super) fn query(
    config: &Config,
    id: &str,
    identity: Option<&Identity>,
    scope: Option<&Scope>,
    query: &str,
    params: &[Value],
    deadline: Option<Instant>,
    max_rows: usize,
) -> Result<db::SqlOutcome, String> {
    session(config, id, identity, scope, deadline, async |tx, _| {
        sql::execute(tx, query, params, max_rows, scope.is_none()).await
    })
}

pub(super) fn batch(
    config: &Config,
    id: &str,
    identity: Option<&Identity>,
    scope: Option<&Scope>,
    statements: &[Statement],
    deadline: Option<Instant>,
) -> Result<Vec<u64>, String> {
    session(config, id, identity, scope, deadline, async |tx, _| {
        sql::batch(tx.client(), statements, scope.is_some()).await
    })
}

pub(super) fn regenerate(
    config: &Config,
    id: &str,
    meta: &PageMeta,
) -> Result<Regenerated, String> {
    session(config, id, None, None, None, async |tx, app| {
        policy::regenerate(tx.client(), app, meta).await
    })
}

pub(super) fn describe(
    config: &Config,
    id: &str,
    views: &[String],
) -> Result<Vec<(String, Vec<String>)>, String> {
    session(config, id, None, None, None, async |tx, app| {
        let mut descriptions = Vec::new();
        for name in views {
            let columns: Vec<String> = tx
                .query(
                    "SELECT column_name::text FROM information_schema.columns
                    WHERE table_schema=$1 AND table_name=$2 ORDER BY ordinal_position",
                    &[&app.schema, name],
                )
                .await
                .map_err(error)?
                .into_iter()
                .map(|r| r.get(0))
                .collect();
            if !columns.is_empty() {
                descriptions.push((name.clone(), columns));
            }
        }
        Ok(descriptions)
    })
}

/// Keep the ladder and the schema change in the same transaction. The table
/// lock serializes concurrent deploys after initial creation.
pub(super) fn migrate(
    config: &Config,
    id: &str,
    meta: &PageMeta,
    files: &[(String, String)],
) -> Result<(usize, Regenerated), String> {
    use sha2::{Digest, Sha256};
    session(config, id, None, None, None, async |tx, app| {
        tx.batch_execute(
            "CREATE TABLE IF NOT EXISTS __toolsite_migrations (
                version integer PRIMARY KEY, name text NOT NULL, digest text NOT NULL
             );
             LOCK TABLE __toolsite_migrations IN EXCLUSIVE MODE",
        )
        .await
        .map_err(error)?;
        let history = tx
            .query(
                "SELECT version,name,digest FROM __toolsite_migrations ORDER BY version",
                &[],
            )
            .await
            .map_err(error)?;
        if history.len() > files.len() {
            return Err("cannot remove an applied migration".into());
        }
        for (index, (name, text)) in files.iter().enumerate() {
            let version = (index + 1) as i32;
            let digest = data_encoding::HEXLOWER.encode(&Sha256::digest(text.as_bytes()));
            if let Some(row) = history.get(index) {
                if row.try_get::<_, i32>(0).map_err(error)? != version
                    || row.try_get::<_, &str>(1).map_err(error)? != name
                    || row.try_get::<_, &str>(2).map_err(error)? != digest
                {
                    return Err(format!(
                        "applied migration {version} changed; append a new file instead"
                    ));
                }
                continue;
            }
            sql::script(tx.client(), text)
                .await
                .map_err(|e| format!("migration {name} failed: {e}"))?;
            tx.execute(
                "INSERT INTO __toolsite_migrations(version,name,digest) VALUES($1,$2,$3)",
                &[&version, name, &digest],
            )
            .await
            .map_err(error)?;
        }
        let result = policy::regenerate(tx.client(), app, meta).await?;
        Ok((history.len(), result))
    })
}
