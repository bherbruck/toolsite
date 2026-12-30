//! One active resident per app across the cluster. A worker renews against
//! the database clock. The local deadline starts before acquisition so
//! delayed replies can never grant extra time.
use crate::{
    Config,
    content::catalog,
    state::leases::{Lease, Taken},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::time::timeout;

const TTL: Duration = Duration::from_secs(15);
const REFRESH: Duration = Duration::from_secs(4);

pub(super) async fn admit(config: &Arc<Config>, app: &str) -> bool {
    let stores = &config.stores;
    let Some(cluster) = &stores.cluster else { return false };
    if cluster.holds(app) {
        return true;
    }
    if cluster.draining.is_cancelled() {
        return false;
    }
    let deadline = Instant::now() + TTL;
    let name = format!("resident:{app}");
    let Ok(Ok(Taken::Lease(lease))) = timeout(REFRESH, stores.leases.acquire(&name, None, TTL)).await else {
        return cluster.holds(app);
    };
    if cluster.draining.is_cancelled() {
        let _ = stores.leases.release(&lease).await;
        return false;
    }
    {
        let mut homes = cluster.homes.lock().unwrap();
        if homes.get(app).is_some_and(|(old, _)| old.epoch >= lease.epoch) {
            return false;
        }
        if homes.insert(app.to_owned(), (lease.clone(), deadline)).is_some() {
            config.residents.stop(app);
            config.connections.close_app(app);
        }
    }
    tokio::spawn(maintain(config.clone(), app.to_owned(), lease));
    true
}

async fn maintain(config: Arc<Config>, app: String, lease: Lease) {
    let stores = &config.stores;
    let cluster = stores.cluster.as_ref().unwrap();
    let pool = &stores.runner.as_ref().unwrap().pool;
    loop {
        tokio::select! {
            _ = cluster.draining.cancelled()=>break,
            _ = tokio::time::sleep(REFRESH)=>{}
        }
        let next = Instant::now() + TTL;
        let renew = async {
            let meta = catalog::of(&config).meta(&app).await?;
            if meta.resident.is_none() || super::workers::pool_for(&meta) != pool {
                return Ok(false);
            }
            stores.leases.renew(&lease, TTL).await
        };
        if !cluster.holds(&app) || !matches!(timeout(REFRESH, renew).await, Ok(Ok(true))) {
            break;
        }
        let mut homes = cluster.homes.lock().unwrap();
        let Some((current, until)) = homes.get_mut(&app) else {
            return;
        };
        if *current != lease {
            return;
        }
        if *until <= Instant::now() {
            break;
        }
        *until = next;
    }
    // Never tear down the instance of a later epoch.
    {
        let mut homes = cluster.homes.lock().unwrap();
        if homes.get(&app).is_none_or(|(current, _)| *current != lease) {
            return;
        }
        homes.remove(&app);
        config.residents.stop(&app);
        config.connections.close_app(&app);
    }
    let _ = timeout(REFRESH, stores.leases.release(&lease)).await;
}
