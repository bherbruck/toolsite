//! Apply changes here first, then tell the other runners.

use crate::{
    runtime::{connections::Hub, resident::Residents},
    state::events::{AppChange, AppEvents},
};
use std::sync::Arc;

pub struct Local {
    pub connections: Arc<Hub>,
    pub residents: Arc<Residents>,
}

impl AppEvents for Local {
    fn app_changed(&self, change: AppChange<'_>) {
        if change.hidden || change.removed {
            self.connections.close_app(change.app);
            self.residents.stop(change.app);
        }
        if let Some(bus) = self.connections.bus.get() {
            bus.invalidate(crate::state::bus::Event::AppChanged {
                app: change.app.into(),
                generation: None,
                hidden: change.hidden,
                removed: change.removed,
                stop: false,
            });
        }
    }
}
