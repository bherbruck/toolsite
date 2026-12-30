//! What happens to an app that every runner must act on: it was hidden, or
//! removed. The store that records the change does not reach the sockets
//! and instances it affects; it says so here, and whoever holds them acts.
//!
//! `runtime::events` applies the change locally. On PostgreSQL it also
//! notifies the other runners so each can close its own connections.

/// One app's change, as the sink hears it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppChange<'a> {
    /// The app, never a page inside it.
    pub app: &'a str,
    /// The app, or a page in it, is hidden now.
    pub hidden: bool,
    /// The app was taken down for good.
    pub removed: bool,
}

/// Where app changes go. A hidden or removed app keeps no live connection
/// open and no resident instance: retraction takes effect on the sockets
/// now, not at their next check.
pub trait AppEvents: Send + Sync {
    fn app_changed(&self, change: AppChange<'_>);
}
