//! Turns: how many of one app's calls may run at the same moment.
//!
//! Not a rate. An app may take any number of requests a minute; this only
//! keeps one app from holding every core while its neighbours wait. Calls
//! past the ceiling wait in order, and the ceiling is never below the
//! number of cores, so an app alone on a site loses no throughput to it.
//!
//! A call waiting on another service gives its turn up until the answer is
//! in (`Turn::lend`): it uses no core, and an app that fetches from its own
//! routes must not wait for itself.
//!
//! Jobs have a ceiling of their own (`platform::schedule`), and a resident
//! instance runs one event at a time already, so neither takes a turn.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// How long a request waits for its turn before the visitor is told the app
/// is busy. Long enough for a burst to drain; short of most proxies' limit.
pub const MAX_WAIT: Duration = Duration::from_secs(30);

pub struct Turns {
    /// `None` lets every call run at once.
    per_app: Option<usize>,
    apps: Mutex<HashMap<String, Arc<Semaphore>>>,
}

/// One call's place among its app's. Given back when dropped.
pub struct Turn {
    line: Arc<Semaphore>,
    permit: Option<OwnedSemaphorePermit>,
}

impl Turns {
    /// Zero means no ceiling.
    pub fn new(per_app: usize) -> Self {
        Self { per_app: (per_app > 0).then_some(per_app.min(Semaphore::MAX_PERMITS)), apps: Default::default() }
    }

    /// Twice the cores, and at least four.
    pub fn default_per_app() -> usize {
        std::thread::available_parallelism().map_or(2, |cores| cores.get()).saturating_mul(2).max(4)
    }

    /// Waits for a turn, however long it takes. `None` when there is no
    /// ceiling.
    pub async fn take(&self, app: &str) -> Option<Turn> {
        let line = self.line(app)?;
        let permit = line.clone().acquire_owned().await.expect("a line is never closed");
        Some(Turn { line, permit: Some(permit) })
    }

    /// `take`, giving up once it has waited for `patience`.
    pub async fn take_within(&self, app: &str, patience: Duration) -> Result<Option<Turn>, Busy> {
        tokio::time::timeout(patience, self.take(app)).await.map_err(|_| {
            tracing::warn!(app, waited_seconds = patience.as_secs(), "request refused: the app's other calls never made room");
            Busy
        })
    }

    fn line(&self, app: &str) -> Option<Arc<Semaphore>> {
        let per_app = self.per_app?;
        let mut apps = self.apps.lock().unwrap();
        if let Some(line) = apps.get(app) {
            return Some(line.clone());
        }
        // A line nobody else holds has nobody in it, so forgetting it loses
        // nothing. Done only when an app arrives, which is rare.
        apps.retain(|_, line| Arc::strong_count(line) > 1);
        Some(apps.entry(app.to_string()).or_insert_with(|| Arc::new(Semaphore::new(per_app))).clone())
    }
}

impl Default for Turns {
    fn default() -> Self {
        Self::new(Self::default_per_app())
    }
}

/// The app had no turn to give in time.
#[derive(Debug)]
pub struct Busy;

impl Turn {
    /// Runs `wait`, which uses no core, with the turn given up, then waits
    /// for one again. Blocking: for a thread that may block.
    pub fn lend<T>(&mut self, wait: impl FnOnce() -> T) -> T {
        self.permit = None;
        let result = wait();
        self.permit = Some(crate::state::wait(self.line.clone().acquire_owned()).expect("a line is never closed"));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn waits(turns: &Turns, app: &str) -> bool {
        tokio::time::timeout(Duration::from_millis(50), turns.take(app)).await.is_err()
    }

    #[tokio::test]
    async fn one_apps_calls_wait_for_each_other_and_not_for_a_neighbours() {
        let turns = Turns::new(2);
        let first = turns.take("busy").await;
        let _second = turns.take("busy").await;
        assert!(waits(&turns, "busy").await, "a third call ran past the ceiling");
        assert!(!waits(&turns, "neighbour").await, "a busy app held up another");
        drop(first);
        assert!(!waits(&turns, "busy").await, "a finished call kept its turn");
    }

    #[tokio::test]
    async fn zero_is_no_ceiling() {
        let turns = Turns::new(0);
        for _ in 0..1_000 {
            assert!(turns.take("app").await.is_none());
        }
    }

    #[tokio::test]
    async fn a_request_gives_up_once_it_has_waited_long_enough() {
        let turns = Turns::new(1);
        let _held = turns.take("app").await;
        assert!(turns.take_within("app", Duration::from_millis(50)).await.is_err());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_call_waiting_on_another_service_lends_its_turn() {
        let turns = Arc::new(Turns::new(1));
        let mut turn = turns.take("app").await.unwrap();
        let (shared, handle) = (turns.clone(), tokio::runtime::Handle::current());
        // Inside the wait the app's only turn is free: this is an app
        // fetching from its own route, which would otherwise never answer.
        let (ran, turn) = tokio::task::spawn_blocking(move || {
            let ran = turn.lend(|| handle.block_on(async { !waits(&shared, "app").await }));
            (ran, turn)
        })
        .await
        .unwrap();
        assert!(ran, "the turn was held through the wait");
        assert!(waits(&turns, "app").await, "the turn was not taken back after it");
        drop(turn);
    }

    #[tokio::test]
    async fn apps_that_went_quiet_are_forgotten() {
        let turns = Turns::new(1);
        let _held = turns.take("busy").await;
        for n in 0..100 {
            turns.take(&format!("app-{n}")).await;
        }
        let apps = turns.apps.lock().unwrap();
        assert!(apps.len() <= 2, "{} lines kept", apps.len());
        assert!(apps.contains_key("busy"));
    }
}
