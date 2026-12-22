//! The taskbar's own settings from `desk.toml` (#244): whether the grid button shows, and
//! whether the pager names every workspace. Read now and followed, so a change in Settings or in
//! the file shows at once.

use alder_config::{ConfigStore, areas::desk};
use alder_config_gio::Followed;

use crate::{Shared, bar};

fn apply(shared: &Shared, config: &alder_config::Config) {
    let mut a = shared.borrow_mut();
    a.grid_button = config.bool(&desk::GRID_BUTTON);
    a.pager_names = config.bool(&desk::PAGER_NAMES);
}

/// Reads the settings and follows the file. Keep the result for as long as the bar runs.
pub fn follow(shared: &Shared) -> Followed {
    let store = shared.borrow().store.clone();
    let (config, diagnostics) = store.get(&desk::SCHEMA);
    for d in &diagnostics {
        tracing::warn!("desk.toml: {d:?}");
    }
    apply(shared, &config);
    let s = shared.clone();
    store.follow(&desk::SCHEMA, move |update| {
        apply(&s, &update.config);
        bar::refresh(&s);
    })
}
