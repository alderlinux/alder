//! The 30-day rule (#785): what has been in the Trash for 30 days or more is removed at start
//! and once a day while Files runs, and the Trash page's band says exactly that. Nothing runs
//! when Files is closed.
use std::time::Duration;

use alder_fileops_gio::GioFs;
use alder_files_model::trash::clear_expired;
use libadwaita::glib;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn run() {
    alder_ui::tasks::spawn_local(async {
        let done = alder_ui::tasks::spawn_blocking(|| {
            clear_expired(&mut GioFs::new(), crate::jobs::wall())
        })
        .await;
        match done {
            Ok((removed, failure)) => {
                if removed > 0 {
                    tracing::info!(removed, "cleared items 30 days old from the Trash");
                }
                if let Some(error) = failure {
                    tracing::warn!(%error, "cannot clear everything that expired from the Trash");
                }
            }
            Err(_) => tracing::warn!("clearing the Trash was interrupted"),
        }
    });
}

/// Clears now, then once a day for as long as the process runs.
pub fn start() {
    run();
    glib::timeout_add_local(DAY, || {
        run();
        glib::ControlFlow::Continue
    });
}
