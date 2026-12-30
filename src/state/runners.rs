//! The runner registry: one row per toolsite process on a database, kept
//! fresh by a heartbeat, so a runner can tell whether it is alone.
//!
//! The combined role may have SQLite apps. It warns if a peer appears
//! because those files cannot be shared (`Stores::sqlite_refusal`). Split
//! roles require shared app Postgres and expect peers. The control process
//! uses the role, pool and address here to find available workers.

use super::placement::Role;
use deadpool_postgres::Pool;
use std::{
    net::IpAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

/// How often a runner says it is alive.
pub const HEARTBEAT: Duration = Duration::from_secs(5);
/// How long after its last heartbeat a runner still counts as live, for
/// the SQLite guard: generous, since a false "alone" is the costly mistake.
pub const LIVE_FOR: Duration = Duration::from_secs(30);
/// Rows of runners gone this long are swept when another registers. They
/// are process records, not data: nothing reads a dead runner's row.
const FORGET_AFTER: Duration = Duration::from_secs(60 * 60);

/// The pool a runner is in when `TOOLSITE_POOL` does not say.
pub const DEFAULT_POOL: &str = "default";
/// The port other runners reach this one on when `TOOLSITE_INTERNAL_PORT`
/// does not say.
pub const DEFAULT_INTERNAL_PORT: u16 = 8081;

/// Validate at both registration and dispatch. A pod advertises a literal
/// address on the private network. Loopback supports single-host workers.
pub fn worker_ip(value: &str) -> Result<IpAddr, String> {
    match value.trim().parse::<IpAddr>() {
        Ok(ip) if ip.is_loopback() => Ok(ip),
        Ok(IpAddr::V4(ip)) if ip.is_private() => Ok(ip.into()),
        Ok(IpAddr::V6(ip)) if ip.is_unique_local() => Ok(ip.into()),
        _ => Err("TOOLSITE_RUNNER_ADDRESS must be a private IPv4, unique-local IPv6 or loopback address".into()),
    }
}

pub struct Runner {
    /// Random per process: a restart is a new runner.
    pub id: String,
    /// What this runner serves, e.g. both `control` and `worker` for `all`.
    pub roles: Vec<String>,
    /// The worker pool it belongs to, from `TOOLSITE_POOL`.
    pub pool: String,
    /// Where other runners reach this one, from `TOOLSITE_RUNNER_ADDRESS`.
    pub address: Option<String>,
    /// The port they reach it on, from `TOOLSITE_INTERNAL_PORT`.
    pub internal_port: u16,
    /// Other live runners at the last heartbeat.
    peers: Mutex<Vec<String>>,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

impl Runner {
    pub fn new(roles: &[&str], pool: &str, address: Option<String>, internal_port: u16) -> Runner {
        Runner {
            id: crate::content::slug::random_token(12),
            roles: roles.iter().map(|role| role.to_string()).collect(),
            pool: pool.to_string(),
            address,
            internal_port,
            peers: Mutex::new(Vec::new()),
        }
    }

    /// Every runner live by its heartbeat, by id: a command that must run
    /// with the server stopped asks first.
    pub async fn live(pool: &Pool) -> Result<Vec<String>, String> {
        let client = pool.get().await.map_err(|e| format!("could not reach Postgres: {}", super::pg::chain(&e)))?;
        let rows = client
            .query(
                "select id from state.runners where heartbeat_at > $1 order by id",
                &[&(now() - LIVE_FOR.as_secs() as i64)],
            )
            .await
            .map_err(|e| format!("could not read the runner registry: {}", super::pg::chain(&e)))?;
        Ok(rows.iter().map(|row| row.get(0)).collect())
    }

    /// Every row of the registry, live or not, as (id, last heartbeat): a
    /// command that must run with the server stopped reads it before and
    /// after, since a runner whose heartbeat stalled past `LIVE_FOR` is not
    /// live by the clock and may still be serving.
    pub async fn registry(pool: &Pool) -> Result<Vec<(String, i64)>, String> {
        let client = pool.get().await.map_err(|e| format!("could not reach Postgres: {}", super::pg::chain(&e)))?;
        let rows = client
            .query("select id, heartbeat_at from state.runners order by id", &[])
            .await
            .map_err(|e| format!("could not read the runner registry: {}", super::pg::chain(&e)))?;
        Ok(rows.iter().map(|row| (row.get(0), row.get(1))).collect())
    }

    /// Other runners live at the last heartbeat, by id.
    pub fn peers(&self) -> Vec<String> {
        self.peers.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Writes this runner's row, or refreshes it, and looks for others.
    /// Returns the other live runners. A row someone swept is written again.
    pub async fn beat(&self, pool: &Pool) -> Result<Vec<String>, String> {
        let client = pool.get().await.map_err(|e| e.to_string())?;
        let at = now();
        client
            .execute(
                "insert into state.runners (id, roles, pool, address, internal_port, started_at, heartbeat_at)
                 values ($1, $2, $3, $4, $5, $6, $6)
                 on conflict (id) do update set heartbeat_at = excluded.heartbeat_at",
                &[&self.id, &self.roles, &self.pool, &self.address, &(self.internal_port as i32), &at],
            )
            .await
            .map_err(|e| format!("could not write this runner's heartbeat: {e}"))?;
        let rows = client
            .query(
                "select id from state.runners where id <> $1 and heartbeat_at > $2 order by id",
                &[&self.id, &(at - LIVE_FOR.as_secs() as i64)],
            )
            .await
            .map_err(|e| format!("could not read the runner registry: {e}"))?;
        let peers: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
        *self.peers.lock().unwrap_or_else(|e| e.into_inner()) = peers.clone();
        Ok(peers)
    }

    /// The first heartbeat, after sweeping rows of runners long gone.
    pub async fn register(&self, pool: &Pool) -> Result<Vec<String>, String> {
        let client = pool.get().await.map_err(|e| e.to_string())?;
        client
            .execute(
                "delete from state.runners where heartbeat_at < $1",
                &[&(now() - FORGET_AFTER.as_secs() as i64)],
            )
            .await
            .map_err(|e| format!("could not sweep the runner registry: {e}"))?;
        drop(client);
        let peers = self.beat(pool).await?;
        report(self, &[], &peers);
        Ok(peers)
    }

    /// Takes this runner's row out, so a restart is not mistaken for a
    /// second runner while the old row is still fresh.
    pub async fn leave(&self, pool: &Pool) {
        self.retire(pool, false).await;
    }

    async fn retire(&self, pool: &Pool, draining: bool) {
        let change = async {
            let client = pool.get().await.map_err(|e| e.to_string())?;
            if draining {
                client.execute("update state.runners set draining = true where id = $1", &[&self.id]).await
            } else {
                client.execute("delete from state.runners where id = $1", &[&self.id]).await
            }
            .map_err(|e| e.to_string())
        };
        match tokio::time::timeout(Duration::from_secs(3), change).await {
            Ok(Ok(_)) if draining => tracing::info!(runner = %self.id, "draining requests"),
            Ok(Ok(_)) => tracing::info!(runner = %self.id, "left the runner registry"),
            Ok(Err(why)) => tracing::warn!(runner = %self.id, %why, "could not update the runner registry on shutdown"),
            Err(_) => tracing::warn!(runner = %self.id, "timed out updating the runner registry on shutdown"),
        }
    }

    /// Own the heartbeat and deregistration in the same task. A heartbeat
    /// racing a delete could otherwise advertise a stopped pod for LIVE_FOR.
    /// Axum starts draining requests when this future completes.
    pub async fn until_shutdown(self: Arc<Self>, pool: Pool) {
        let mut ticks = tokio::time::interval(HEARTBEAT);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticks.tick().await;
        let stop = shutdown_signal();
        tokio::pin!(stop);
        loop {
            tokio::select! {
                biased;
                _ = &mut stop => break,
                _ = ticks.tick() => {}
            }
            let before = self.peers();
            match tokio::time::timeout(HEARTBEAT, self.beat(&pool)).await {
                Ok(Ok(peers)) => report(&self, &before, &peers),
                Ok(Err(why)) => tracing::warn!(runner = %self.id, %why, "heartbeat failed"),
                Err(_) => tracing::warn!(runner = %self.id, "heartbeat timed out"),
            }
        }
        let drain = matches!(Role::from_runner(&self), Role::Worker | Role::Control | Role::ControlEdge | Role::Edge | Role::Http);
        self.retire(&pool, drain).await;
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        tokio::select! {
            _ = term.recv() => return,
            _ = tokio::signal::ctrl_c() => return,
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

fn report(runner: &Runner, before: &[String], now: &[String]) {
    let me = &runner.id;
    if Role::from_runner(runner) != Role::All {
        if before != now {
            tracing::debug!(runner = %me, peers = now.len(), "runner membership changed");
        }
        return;
    }
    if now.is_empty() {
        if !before.is_empty() {
            tracing::info!(runner = %me, "alone on the database again: app databases are served");
        }
        return;
    }
    if before != now {
        tracing::error!(
            runner = %me,
            others = %now.join(", "),
            "another toolsite runner is live on this database; app databases are SQLite files on one \
             volume, so this runner refuses them until it is alone"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_addresses_are_local_numeric_ips() {
        for address in ["10.0.1.4", "172.16.0.15", "192.168.1.2", "fd12::5", "127.0.0.1", "::1"] {
            assert_eq!(worker_ip(address).unwrap().to_string(), address);
        }
        for address in ["", "host", "0.0.0.0", "169.254.1.2", "192.0.2.1", "10.0.0.1:80", "::", "fe80::2", "2001:db8::1"] {
            assert!(worker_ip(address).is_err(), "{address}");
        }
    }
}
