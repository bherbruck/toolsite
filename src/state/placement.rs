//! Discovery uses the runner registry. A worker must also prove it knows
//! the site key before the gateway sends any application traffic.
use super::{
    Backend, Stores,
    runners::{self, Runner},
};
use std::{
    net::SocketAddr,
    sync::atomic::{AtomicUsize, Ordering},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    #[default]
    All,
    Control,
    Worker,
    Http,
}

impl Role {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "all" | "control,worker" => Ok(Self::All),
            "control" => Ok(Self::Control),
            "worker" => Ok(Self::Worker),
            "http" => Ok(Self::Http),
            _ => Err("TOOLSITE_ROLE must be all, control, worker or http".into()),
        }
    }

    pub fn labels(self) -> &'static [&'static str] {
        match self {
            Self::All => &["control", "worker"],
            Self::Control => &["control"],
            Self::Worker => &["worker"],
            Self::Http => &["http"],
        }
    }

    pub(super) fn from_runner(runner: &Runner) -> Self {
        match runner.roles.as_slice() {
            [role] if role == "worker" => Self::Worker,
            [role] if role == "control" => Self::Control,
            [role] if role == "http" => Self::Http,
            _ => Self::All,
        }
    }
}

pub struct Cluster {
    pub(crate) key: [u8; 32],
    cursor: AtomicUsize,
}

impl Cluster {
    pub(super) fn new(key: &[u8; 32]) -> Self {
        Self {
            key: crate::seal::derive(key, "toolsite/worker/v1"),
            cursor: AtomicUsize::new(0),
        }
    }

    pub(crate) async fn candidates(&self, stores: &Stores, pool: &str) -> Result<Vec<(String, SocketAddr)>, String> {
        let Backend::Postgres(pg) = &stores.backend else {
            return Err("worker discovery requires PostgreSQL".into());
        };
        let client = pg.pool.get().await.map_err(|e| e.to_string())?;
        let rows: Vec<tokio_postgres::Row> = client
            .query(
                "SELECT id, address, internal_port FROM state.runners
             WHERE roles = ARRAY['worker']::text[] AND pool = $1 AND address IS NOT NULL
             AND NOT draining AND heartbeat_at > extract(epoch from now())::bigint - 15 ORDER BY id",
                &[&pool],
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut candidates: Vec<_> = rows
            .into_iter()
            .filter_map(|row| {
                let ip = runners::worker_ip(row.get(1)).ok()?;
                let port = u16::try_from(row.get::<_, i32>(2)).ok()?;
                (port != 0).then(|| (row.get(0), SocketAddr::new(ip, port)))
            })
            .collect();
        let len = candidates.len();
        if len > 1 {
            candidates.rotate_left(self.cursor.fetch_add(1, Ordering::Relaxed) % len);
        }
        Ok(candidates)
    }
}
