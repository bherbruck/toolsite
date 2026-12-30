//! The edge only picks a candidate. Workers independently enforce the pool and
//! acquire an epoch-fenced resident lease before admitting a resident app.
use super::{
    Backend, Stores,
    leases::Lease,
    runners::{self, Runner},
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    #[default]
    All,
    Control,
    ControlEdge,
    Edge,
    Worker,
    Http,
}

impl Role {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "all" | "control,worker" | "all,builder" => Ok(Self::All),
            "control" => Ok(Self::Control),
            "control,edge" | "edge,control" => Ok(Self::ControlEdge),
            "edge" => Ok(Self::Edge),
            "worker" => Ok(Self::Worker),
            "http" => Ok(Self::Http),
            _ => Err(
                "TOOLSITE_ROLE must be all, control,edge, edge, control, worker, http, builder or all,builder".into(),
            ),
        }
    }

    pub fn labels(self) -> &'static [&'static str] {
        match self {
            Self::All => &["control", "worker"],
            Self::Control => &["control"],
            Self::ControlEdge => &["control", "edge"],
            Self::Edge => &["edge"],
            Self::Worker => &["worker"],
            Self::Http => &["http"],
        }
    }

    pub(super) fn from_runner(runner: &Runner) -> Self {
        Self::parse(&runner.roles.join(",")).unwrap_or_default()
    }
}

pub struct Cluster {
    pub(crate) key: [u8; 32],
    pub(crate) homes: Mutex<HashMap<String, (Lease, Instant)>>,
    pub(crate) draining: CancellationToken,
    pub(crate) admission: Arc<Semaphore>,
}

fn score(app: &str, id: &str) -> [u8; 32] {
    Sha256::digest(format!("{app}\0{id}").as_bytes()).into()
}

impl Cluster {
    pub(super) fn new(key: &[u8; 32]) -> Self {
        Self {
            key: crate::seal::derive(key, "toolsite/worker/v1"),
            homes: Mutex::new(HashMap::new()),
            draining: CancellationToken::new(),
            admission: Arc::new(Semaphore::new(1024)),
        }
    }

    pub fn drain(&self) {
        self.draining.cancel();
    }

    pub(crate) fn holds(&self, app: &str) -> bool {
        !self.draining.is_cancelled()
            && self
                .homes
                .lock()
                .unwrap()
                .get(app)
                .is_some_and(|(_, until)| Instant::now() < *until)
    }

    /// A live lease always wins over hashing, even during a rollout. A worker
    /// without that lease will refuse the request until the old epoch expires.
    pub(crate) async fn candidates(
        &self,
        stores: &Stores,
        pool: &str,
        app: &str,
        resident: bool,
        control: bool,
    ) -> Result<Vec<(String, SocketAddr)>, String> {
        let Backend::Postgres(pg) = &stores.backend else {
            return Err("worker discovery requires PostgreSQL".into());
        };
        let client = pg.pool.get().await.map_err(|e| e.to_string())?;
        let role = if control { "control" } else { "worker" };
        let lease = if resident {
            format!("resident:{app}")
        } else {
            String::new()
        };
        let rows: Vec<tokio_postgres::Row> = client
            .query(
                "SELECT id, address, internal_port FROM state.runners
             WHERE roles = ARRAY[$2]::text[] AND (pool = $1 OR $2 = 'control') AND address IS NOT NULL
             AND NOT draining AND heartbeat_at > extract(epoch from now())::bigint - 15
             AND NOT EXISTS (SELECT 1 FROM state.leases WHERE name=$3 AND holder<>state.runners.id
               AND expires_at > (extract(epoch from clock_timestamp()) * 1000)::bigint)",
                &[&pool, &role, &lease],
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut candidates: Vec<(String, SocketAddr)> = rows
            .into_iter()
            .filter_map(|row| {
                let ip = runners::worker_ip(row.get(1)).ok()?;
                let port = u16::try_from(row.get::<_, i32>(2)).ok()?;
                (port != 0).then(|| (row.get(0), SocketAddr::new(ip, port)))
            })
            .collect();
        candidates.sort_by_cached_key(|(id, _)| std::cmp::Reverse(score(app, id)));
        Ok(candidates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adding_a_worker_keeps_existing_relative_order() {
        let ranked = |ids: &[&str]| {
            let mut v: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
            v.sort_by_cached_key(|id| score("reports", id));
            v
        };
        let mut more = ranked(&["c", "a", "d", "b"]);
        more.retain(|s| s != "d");
        assert_eq!(more, ranked(&["b", "c", "a"]));
        assert_ne!(score("other", "a"), score("reports", "a"));
    }
}
