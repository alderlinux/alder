//! What the Groves icon in the taskbar shows (#249): a progress bar while groves are made or
//! updated, and attention when one needs the user. It is sent as the Unity launcher-entry signal,
//! `com.canonical.Unity.LauncherEntry.Update`, which Plasma's task manager reads too and which
//! Alder's taskbar reads (#244). The numbers are pure and tested here; sending is `Sender`.

use std::collections::HashSet;

use groves_kernel::GroveId;
use relm4::gtk::gio;
use relm4::gtk::glib::{self, prelude::ToVariant};

/// The desktop entry the signal names. The taskbar matches its tile by this.
pub const APP_URI: &str = "application://dev.alderlinux.Groves.desktop";
const PATH: &str = "/com/canonical/unity/launcherentry/1";
const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";

/// What the icon shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    /// The bar, 0 to 1, or none when no job is running.
    pub progress: Option<f64>,
    /// A grove needs the user.
    pub urgent: bool,
}

/// How far a job's own progress text says it is: `"9 of 14: openssl"` is 9 of 14.
#[must_use]
pub fn fraction(text: &str) -> Option<f64> {
    let mut words = text.split_whitespace();
    let done: f64 = words.next()?.parse().ok()?;
    if words.next()? != "of" {
        return None;
    }
    let total: f64 = words.next()?.trim_end_matches(':').parse().ok()?;
    (total > 0.0).then(|| (done / total).clamp(0.0, 1.0))
}

/// The bar for a batch of jobs. `running` is the fraction of each job under way (0 when it does not
/// say), `queued` the jobs waiting their turn and `finished` the ones already done in this batch.
#[must_use]
pub fn progress(running: &[f64], queued: u32, finished: u32) -> Option<f64> {
    let waiting = u32::try_from(running.len()).unwrap_or(u32::MAX) + queued;
    if waiting == 0 {
        return None;
    }
    let total = f64::from(waiting + finished);
    let sum: f64 = running.iter().sum();
    Some(((f64::from(finished) + sum) / total).clamp(0.0, 1.0))
}

/// Counts the jobs of one batch: from the first job to start until none is left.
#[derive(Default)]
pub struct Batch {
    busy: HashSet<GroveId>,
    finished: u32,
}

impl Batch {
    /// Note which groves are busy now. Returns how many finished since the last call, and resets
    /// the count once nothing is busy and nothing is queued.
    pub fn step(&mut self, busy: HashSet<GroveId>, queued: u32) -> u32 {
        let gone = u32::try_from(self.busy.difference(&busy).count()).unwrap_or(u32::MAX);
        self.finished += gone;
        self.busy = busy;
        let finished = self.finished;
        if self.busy.is_empty() && queued == 0 {
            self.finished = 0;
        }
        finished
    }

    /// Jobs finished in the batch so far.
    #[must_use]
    pub const fn finished(&self) -> u32 {
        self.finished
    }
}

/// The signal's arguments: `(s app_uri, a{sv} properties)`, as libunity and Plasma read them.
#[must_use]
pub fn payload(entry: Entry) -> glib::Variant {
    let props = glib::VariantDict::new(None);
    props.insert("progress-visible", entry.progress.is_some());
    props.insert("urgent", entry.urgent);
    if let Some(p) = entry.progress {
        props.insert("progress", p);
    }
    glib::Variant::tuple_from_iter([APP_URI.to_variant(), props.end()])
}

/// Sends the entry when it changes.
#[derive(Default)]
pub struct Sender {
    last: Option<Entry>,
}

impl Sender {
    /// Send `entry` on `connection` unless it is what was sent last.
    pub fn send(&mut self, connection: Option<&gio::DBusConnection>, entry: Entry) {
        let idle = Entry {
            progress: None,
            urgent: false,
        };
        // Nothing was shown and nothing is to be shown: say nothing.
        if self.last == Some(entry) || (self.last.is_none() && entry == idle) {
            return;
        }
        let Some(conn) = connection else { return };
        match conn.emit_signal(None, PATH, INTERFACE, "Update", Some(&payload(entry))) {
            Ok(()) => self.last = Some(entry),
            Err(e) => tracing::warn!("could not send the launcher entry: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_count_in_the_progress_text_is_the_fraction() {
        assert_eq!(fraction("9 of 14: openssl"), Some(9.0 / 14.0));
        assert_eq!(fraction("3 of 3"), Some(1.0));
        assert_eq!(fraction("Making the container"), None);
        assert_eq!(fraction("0 of 0"), None);
    }

    #[test]
    fn a_batch_of_four_with_one_done_and_one_half_through_is_three_eighths() {
        // One finished, one half through, two waiting: (1 + 0.5) / 4.
        assert_eq!(progress(&[0.5], 2, 1), Some(0.375));
        assert_eq!(progress(&[], 0, 3), None);
        assert_eq!(progress(&[0.0], 0, 0), Some(0.0));
    }

    #[test]
    fn the_signal_is_the_unity_form_with_the_groves_desktop_entry() {
        let v = payload(Entry {
            progress: Some(0.25),
            urgent: true,
        });
        assert_eq!(v.type_().as_str(), "(sa{sv})");
        let (uri, props): (String, glib::VariantDict) = v.get().expect("a (sa{sv})");
        assert_eq!(uri, "application://dev.alderlinux.Groves.desktop");
        assert_eq!(props.lookup::<f64>("progress").expect("ok"), Some(0.25));
        assert_eq!(
            props.lookup::<bool>("progress-visible").expect("ok"),
            Some(true)
        );
        assert_eq!(props.lookup::<bool>("urgent").expect("ok"), Some(true));
        // Idle: the bar is hidden and carries no value.
        let idle = payload(Entry {
            progress: None,
            urgent: false,
        });
        let (_, props): (String, glib::VariantDict) = idle.get().expect("a (sa{sv})");
        assert_eq!(
            props.lookup::<bool>("progress-visible").expect("ok"),
            Some(false)
        );
        assert_eq!(props.lookup::<f64>("progress").expect("ok"), None);
    }

    fn id(n: u8) -> GroveId {
        GroveId::parse(&format!("{n:032x}")).expect("an id")
    }

    #[test]
    fn a_batch_counts_what_left_and_starts_over_when_it_is_empty() {
        let mut b = Batch::default();
        assert_eq!(b.step(HashSet::from([id(1)]), 1), 0);
        assert_eq!(b.step(HashSet::from([id(2)]), 0), 1);
        assert_eq!(b.step(HashSet::new(), 0), 2);
        assert_eq!(b.finished(), 0);
    }
}
