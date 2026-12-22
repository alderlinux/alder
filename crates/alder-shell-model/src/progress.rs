//! Progress and counts on a taskbar icon (#244): what apps say through the launcher-entry
//! D-Bus signal (`com.canonical.Unity.LauncherEntry.Update(s app_uri, a{sv} properties)`), kept
//! as a pure map so the bar only draws it.
//!
//! The signal names the app as `application://<desktop id>.desktop` and carries only the
//! properties that changed: `progress` (0.0 to 1.0), `progress-visible`, `count`,
//! `count-visible` and `urgent`. An app that sends `progress-visible = false` has no bar; one that
//! sends nothing more keeps what it had. A bar that is never cleared would stay forever, so
//! [`Entries::forget`] drops an app whose last window closed and nothing says it is running.

use std::collections::BTreeMap;

use crate::AppId;

/// A value of the signal's property dictionary, reduced to what is read.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Float(f64),
    Int(i64),
    /// Anything else (a string, an array): ignored.
    Other,
}

/// What one app shows on its icon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// The fraction done, 0.0 to 1.0, while the app shows a bar.
    pub progress: Option<f64>,
    /// The count badge, while the app shows one.
    pub count: Option<u32>,
    /// The app asks for attention.
    pub urgent: bool,
}

impl Entry {
    fn is_empty(&self) -> bool {
        self.progress.is_none() && self.count.is_none() && !self.urgent
    }
}

/// The app a launcher-entry URI names: `application://org.kde.dolphin.desktop` is `org.kde.dolphin`.
/// Any other scheme, or nothing after it, names no app.
pub fn app_of_uri(uri: &str) -> Option<AppId> {
    let id = uri.strip_prefix("application://")?;
    let id = id.trim_end_matches('/');
    if id.is_empty() {
        None
    } else {
        Some(AppId::new(id))
    }
}

/// The fractions that mean a bar: finite, and clamped into 0.0 to 1.0.
fn fraction(v: f64) -> Option<f64> {
    if v.is_finite() {
        Some(v.clamp(0.0, 1.0))
    } else {
        None
    }
}

/// Every app's entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entries {
    map: BTreeMap<AppId, Entry>,
    /// The last fraction an app sent, kept while `progress-visible` is off, so turning the bar on
    /// shows where it was.
    last: BTreeMap<AppId, f64>,
}

impl Entries {
    pub fn new() -> Self {
        Self::default()
    }

    /// What `app` shows, if anything.
    pub fn get(&self, app: &AppId) -> Option<&Entry> {
        self.map.get(app)
    }

    /// Apply one `Update` signal. Unknown properties and wrong types are ignored; an entry that
    /// ends up showing nothing is removed.
    pub fn update(&mut self, uri: &str, props: &[(String, Value)]) {
        let Some(app) = app_of_uri(uri) else {
            return;
        };
        let mut entry = self.map.remove(&app).unwrap_or_default();
        let mut visible = entry.progress.is_some();
        let mut count_visible = entry.count.is_some();
        let mut count = entry.count;
        let mut last = self.last.get(&app).copied();
        for (key, value) in props {
            match (key.as_str(), value) {
                ("progress", Value::Float(f)) => last = fraction(*f).or(last),
                ("progress-visible", Value::Bool(b)) => visible = *b,
                ("count", Value::Int(n)) => count = u32::try_from(*n).ok(),
                ("count-visible", Value::Bool(b)) => count_visible = *b,
                ("urgent", Value::Bool(b)) => entry.urgent = *b,
                _ => {}
            }
        }
        entry.progress = if visible { last.or(Some(0.0)) } else { None };
        entry.count = if count_visible { count } else { None };
        if let Some(l) = last {
            self.last.insert(app.clone(), l);
        }
        if !entry.is_empty() {
            self.map.insert(app, entry);
        }
    }

    /// Drop everything known about `app`.
    pub fn forget(&mut self, app: &AppId) {
        self.map.remove(app);
        self.last.remove(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const FILES: &str = "application://org.kde.dolphin.desktop";

    fn app() -> AppId {
        AppId::new("org.kde.dolphin")
    }

    fn p(k: &str, v: Value) -> (String, Value) {
        (k.to_owned(), v)
    }

    #[test]
    fn the_uri_names_the_desktop_id() {
        assert_eq!(app_of_uri(FILES), Some(app()));
        assert_eq!(app_of_uri("file:///x.desktop"), None);
        assert_eq!(app_of_uri("application://"), None);
    }

    #[test]
    fn a_visible_fraction_is_a_bar_and_hiding_it_removes_it() {
        let mut e = Entries::new();
        e.update(
            FILES,
            &[
                p("progress", Value::Float(0.4)),
                p("progress-visible", Value::Bool(true)),
            ],
        );
        assert_eq!(e.get(&app()).and_then(|x| x.progress), Some(0.4));
        e.update(FILES, &[p("progress-visible", Value::Bool(false))]);
        assert_eq!(e.get(&app()), None);
    }

    #[test]
    fn a_signal_changes_only_what_it_carries() {
        let mut e = Entries::new();
        e.update(
            FILES,
            &[
                p("count", Value::Int(3)),
                p("count-visible", Value::Bool(true)),
            ],
        );
        e.update(FILES, &[p("urgent", Value::Bool(true))]);
        let got = e.get(&app()).cloned().unwrap_or_default();
        assert_eq!((got.count, got.urgent), (Some(3), true));
    }

    #[test]
    fn a_bar_turned_back_on_shows_where_it_was() {
        let mut e = Entries::new();
        e.update(
            FILES,
            &[
                p("progress", Value::Float(0.7)),
                p("progress-visible", Value::Bool(true)),
            ],
        );
        e.update(FILES, &[p("progress-visible", Value::Bool(false))]);
        e.update(FILES, &[p("progress-visible", Value::Bool(true))]);
        assert_eq!(e.get(&app()).and_then(|x| x.progress), Some(0.7));
    }

    #[test]
    fn forgetting_an_app_clears_it() {
        let mut e = Entries::new();
        e.update(FILES, &[p("urgent", Value::Bool(true))]);
        e.forget(&app());
        assert_eq!(e.get(&app()), None);
    }

    fn value() -> impl Strategy<Value = Value> {
        prop_oneof![
            any::<bool>().prop_map(Value::Bool),
            any::<f64>().prop_map(Value::Float),
            any::<i64>().prop_map(Value::Int),
            Just(Value::Other),
        ]
    }

    proptest! {
        // The bar never leaves 0 to 1, whatever an app sends.
        #[test]
        fn a_shown_fraction_is_always_between_zero_and_one(
            props in proptest::collection::vec(
                (prop_oneof![Just("progress"), Just("progress-visible"), Just("count"), Just("urgent"), Just("x")], value()),
                0..12,
            ),
        ) {
            let mut e = Entries::new();
            let props: Vec<(String, Value)> = props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
            e.update(FILES, &props);
            if let Some(f) = e.get(&app()).and_then(|x| x.progress) {
                prop_assert!((0.0..=1.0).contains(&f));
            }
        }

        // An entry that shows nothing is not kept.
        #[test]
        fn an_empty_entry_is_never_stored(
            props in proptest::collection::vec(
                (prop_oneof![Just("progress-visible"), Just("count-visible"), Just("urgent")], any::<bool>().prop_map(Value::Bool)),
                0..8,
            ),
        ) {
            let mut e = Entries::new();
            let props: Vec<(String, Value)> = props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
            e.update(FILES, &props);
            if let Some(x) = e.get(&app()) {
                prop_assert!(x.progress.is_some() || x.count.is_some() || x.urgent);
            }
        }
    }
}
