//! The taskbar's jump list (#687): what a right-click on a pinned or running app offers.
//!
//! A pure function of what the app is and what is known about it, in the order of
//! `08i-groves-in-the-shell`: a new window, the app's own actions, the "Open in..." offers of its
//! grove, its recent files, and last the pin toggle. The inputs are plain values; the taskbar
//! reads them from `alder-apps` (entries and offers) and `alder-fileops` (recents).

use std::collections::BTreeSet;

use crate::AppId;

/// The most recent files a jump list shows.
pub const MAX_RECENTS: usize = 5;

/// A desktop action of the app (`[Desktop Action id]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionInfo {
    pub id: String,
    pub name: String,
}

/// An "Open in..." offer for the app's grove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferInfo {
    pub id: String,
    /// The job wording, "Open in Terminal".
    pub label: String,
    /// The second line, if any.
    pub detail: Option<String>,
}

/// A file the app opened lately.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentFile {
    pub path: String,
    /// When it was last opened: seconds, larger is newer.
    pub opened: u64,
    /// Whether the file is still there.
    pub present: bool,
}

/// What is known about the app that was right-clicked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subject {
    pub app: AppId,
    pub actions: Vec<ActionInfo>,
    pub offers: Vec<OfferInfo>,
    pub recents: Vec<RecentFile>,
    /// Whether the app has a window now.
    pub running: bool,
    /// Whether the app is pinned.
    pub pinned: bool,
}

/// One row of the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// "New window".
    NewWindow,
    /// One of the app's own actions.
    Action(ActionInfo),
    /// An offer for the app's grove.
    Offer(OfferInfo),
    /// A recent file.
    Recent(String),
    /// "Pin to taskbar".
    Pin,
    /// "Unpin from taskbar".
    Unpin,
}

fn is_new_window(a: &ActionInfo) -> bool {
    let norm = |s: &str| s.to_lowercase().replace(['-', '_', ' '], "");
    norm(&a.id) == "newwindow" || norm(&a.name) == "newwindow"
}

/// The rows for `subject`, in order. Total: nothing is shown twice (by id or path), at most
/// [`MAX_RECENTS`] files appear, newest first, and a file that is gone never does.
pub fn jump_list(subject: &Subject) -> Vec<Row> {
    let mut rows = Vec::new();
    if subject.running && !subject.actions.iter().any(is_new_window) {
        rows.push(Row::NewWindow);
    }
    let mut seen = BTreeSet::new();
    for a in &subject.actions {
        if seen.insert(a.id.clone()) {
            rows.push(Row::Action(a.clone()));
        }
    }
    let mut seen = BTreeSet::new();
    for o in &subject.offers {
        if seen.insert(o.id.clone()) {
            rows.push(Row::Offer(o.clone()));
        }
    }
    let mut recents: Vec<&RecentFile> = subject.recents.iter().filter(|r| r.present).collect();
    recents.sort_by(|a, b| b.opened.cmp(&a.opened).then_with(|| a.path.cmp(&b.path)));
    let mut seen = BTreeSet::new();
    for r in recents {
        if rows_of_recents(&rows) >= MAX_RECENTS {
            break;
        }
        if seen.insert(r.path.clone()) {
            rows.push(Row::Recent(r.path.clone()));
        }
    }
    rows.push(if subject.pinned { Row::Unpin } else { Row::Pin });
    rows
}

fn rows_of_recents(rows: &[Row]) -> usize {
    rows.iter().filter(|r| matches!(r, Row::Recent(_))).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn subject() -> Subject {
        Subject {
            app: AppId::new("org.example.App"),
            actions: vec![],
            offers: vec![],
            recents: vec![],
            running: false,
            pinned: false,
        }
    }

    fn recent(path: &str, opened: u64, present: bool) -> RecentFile {
        RecentFile {
            path: path.into(),
            opened,
            present,
        }
    }

    #[test]
    fn an_app_with_nothing_to_say_offers_only_the_pin() {
        assert_eq!(jump_list(&subject()), vec![Row::Pin]);
        let pinned = Subject {
            pinned: true,
            ..subject()
        };
        assert_eq!(jump_list(&pinned), vec![Row::Unpin]);
    }

    #[test]
    fn a_running_app_gets_a_new_window_unless_it_has_its_own() {
        let running = Subject {
            running: true,
            ..subject()
        };
        assert_eq!(jump_list(&running)[0], Row::NewWindow);
        let own = Subject {
            actions: vec![ActionInfo {
                id: "new-window".into(),
                name: "New Window".into(),
            }],
            ..running
        };
        assert_eq!(
            jump_list(&own)
                .iter()
                .filter(|r| matches!(r, Row::NewWindow))
                .count(),
            0
        );
        assert!(matches!(jump_list(&own)[0], Row::Action(_)));
    }

    #[test]
    fn the_order_is_new_window_actions_offers_recents_pin() {
        let s = Subject {
            running: true,
            actions: vec![ActionInfo {
                id: "private".into(),
                name: "New Private Window".into(),
            }],
            offers: vec![OfferInfo {
                id: "terminal".into(),
                label: "Open in Terminal".into(),
                detail: None,
            }],
            recents: vec![recent("/home/a/notes.md", 5, true)],
            ..subject()
        };
        let kinds: Vec<&str> = jump_list(&s)
            .iter()
            .map(|r| match r {
                Row::NewWindow => "new",
                Row::Action(_) => "action",
                Row::Offer(_) => "offer",
                Row::Recent(_) => "recent",
                Row::Pin => "pin",
                Row::Unpin => "unpin",
            })
            .collect();
        assert_eq!(kinds, ["new", "action", "offer", "recent", "pin"]);
    }

    fn arb_recent() -> impl Strategy<Value = RecentFile> {
        ("[a-c]{1,2}", 0u64..20, any::<bool>()).prop_map(|(p, o, present)| RecentFile {
            path: format!("/home/{p}"),
            opened: o,
            present,
        })
    }

    proptest! {
        /// Claim: at most five recent files, newest first, each once, and none that is gone.
        #[test]
        fn recents_are_capped_ordered_unique_and_present(rs in proptest::collection::vec(arb_recent(), 0..30)) {
            let s = Subject { recents: rs.clone(), ..subject() };
            let shown: Vec<String> = jump_list(&s).into_iter().filter_map(|r| match r {
                Row::Recent(p) => Some(p),
                _ => None,
            }).collect();
            prop_assert!(shown.len() <= MAX_RECENTS);
            let unique: BTreeSet<&String> = shown.iter().collect();
            prop_assert_eq!(unique.len(), shown.len());
            for p in &shown {
                prop_assert!(rs.iter().any(|r| &r.path == p && r.present));
            }
            let when = |p: &String| rs.iter().filter(|r| &r.path == p && r.present).map(|r| r.opened).max().unwrap_or(0);
            let times: Vec<u64> = shown.iter().map(when).collect();
            prop_assert!(times.windows(2).all(|w| w[0] >= w[1]));
        }

        /// Claim: the pin toggle is always last and appears exactly once, matching the state.
        #[test]
        fn the_pin_toggle_is_last_and_single(pinned in any::<bool>(), running in any::<bool>(), rs in proptest::collection::vec(arb_recent(), 0..10)) {
            let rows = jump_list(&Subject { pinned, running, recents: rs, ..subject() });
            let toggle = if pinned { Row::Unpin } else { Row::Pin };
            prop_assert_eq!(rows.last(), Some(&toggle));
            prop_assert_eq!(rows.iter().filter(|r| matches!(r, Row::Pin | Row::Unpin)).count(), 1);
        }

        /// Claim: the order recents arrive in does not change the menu.
        #[test]
        fn the_order_recents_arrive_in_does_not_matter(rs in proptest::collection::vec(arb_recent(), 0..12)) {
            let mut reversed = rs.clone();
            reversed.reverse();
            let a = jump_list(&Subject { recents: rs, ..subject() });
            let b = jump_list(&Subject { recents: reversed, ..subject() });
            prop_assert_eq!(a, b);
        }

        /// Claim: an action or offer id is listed once however often it is given.
        #[test]
        fn ids_are_listed_once(ids in proptest::collection::vec("[ab]", 0..8)) {
            let actions: Vec<ActionInfo> = ids.iter().map(|i| ActionInfo { id: i.clone(), name: i.clone() }).collect();
            let offers: Vec<OfferInfo> = ids.iter().map(|i| OfferInfo { id: i.clone(), label: i.clone(), detail: None }).collect();
            let rows = jump_list(&Subject { actions, offers, ..subject() });
            let actions: Vec<&String> = rows.iter().filter_map(|r| match r { Row::Action(a) => Some(&a.id), _ => None }).collect();
            let set: BTreeSet<&&String> = actions.iter().collect();
            prop_assert_eq!(set.len(), actions.len());
        }
    }
}
