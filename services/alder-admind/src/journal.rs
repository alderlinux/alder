use alder_admin::{Event, Journal};

/// Every call, to the journal through `tracing`: who, what, and the outcome.
#[derive(Debug, Default)]
pub struct TracingJournal;

impl Journal for TracingJournal {
    fn record(&mut self, event: Event) {
        match event {
            Event::Signal {
                caller,
                pid,
                start_time,
                signal,
                outcome,
            } => tracing::info!(
                uid = ?caller.uid,
                pid = ?caller.pid,
                peer = %caller.bus_name,
                target = pid,
                start_time,
                signal = %signal,
                outcome = %outcome,
                "SignalProcess"
            ),
        }
    }
}
