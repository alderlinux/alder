//! The taskbar's hover cards (design v3, `03-taskbar.png`): one card for each window of the app
//! under the pointer, after a short delay, staying while the pointer is on the icon or the cards.
//!
//! Core tier, sans-IO. [`step`] is the hover machine, `(state, event, now) -> (state, command)`;
//! [`deadline`] says when the caller must call it with [`Event::Tick`]. [`cards`] says what the
//! cards show. Nothing here reads a clock or draws.
//!
//! Rules:
//! 1. Resting on an icon for [`SHOW_DELAY`] shows its cards; leaving before that shows nothing.
//! 2. With cards showing, moving to another icon switches at once: no second delay.
//! 3. Leaving the icon and the cards hides them after [`HIDE_GRACE`], so the pointer can cross
//!    the gap between the icon and its cards.
//! 4. A click on an icon hides the cards (the click did something).

use crate::notify::Millis;
use crate::{AppId, Desktops, Window, WindowId, WindowList};

/// Token `shell.preview-delay-ms`.
pub const SHOW_DELAY: Millis = Millis(350);
pub const HIDE_GRACE: Millis = Millis(200);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hover {
    Idle,
    /// The pointer is on an icon; the cards show at `at`.
    Waiting {
        app: AppId,
        at: Millis,
    },
    Shown {
        app: AppId,
    },
    /// The pointer left; the cards hide at `at` unless it comes back.
    Leaving {
        app: AppId,
        at: Millis,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The pointer entered the icon of an app that has windows.
    Enter(AppId),
    /// The pointer left an icon.
    Leave,
    CardsEnter,
    CardsLeave,
    /// A click on an icon.
    Click,
    /// The caller's timer fired.
    Tick,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    None,
    Show(AppId),
    Hide,
}

pub fn step(state: &Hover, event: &Event, now: Millis) -> (Hover, Command) {
    use Command as C;
    use Event as E;
    use Hover as H;
    match (state, event) {
        (H::Idle, E::Enter(app)) => (
            H::Waiting {
                app: app.clone(),
                at: now.after(SHOW_DELAY),
            },
            C::None,
        ),
        (H::Idle, _) => (H::Idle, C::None),

        (H::Waiting { app, at }, E::Tick) if now >= *at => {
            (H::Shown { app: app.clone() }, C::Show(app.clone()))
        }
        (H::Waiting { .. }, E::Leave | E::Click) => (H::Idle, C::None),
        (H::Waiting { .. }, E::Enter(app)) => (
            H::Waiting {
                app: app.clone(),
                at: now.after(SHOW_DELAY),
            },
            C::None,
        ),

        (H::Shown { app }, E::Enter(other)) if other != app => {
            (H::Shown { app: other.clone() }, C::Show(other.clone()))
        }
        (H::Shown { app }, E::Leave | E::CardsLeave) => (
            H::Leaving {
                app: app.clone(),
                at: now.after(HIDE_GRACE),
            },
            C::None,
        ),
        (H::Shown { .. } | H::Leaving { .. }, E::Click) => (H::Idle, C::Hide),

        (H::Leaving { app, .. }, E::Enter(a)) if a == app => {
            (H::Shown { app: app.clone() }, C::None)
        }
        (H::Leaving { app, .. }, E::CardsEnter) => (H::Shown { app: app.clone() }, C::None),
        (H::Leaving { .. }, E::Enter(other)) => {
            (H::Shown { app: other.clone() }, C::Show(other.clone()))
        }
        (H::Leaving { at, .. }, E::Tick) if now >= *at => (H::Idle, C::Hide),

        (s, _) => (s.clone(), C::None),
    }
}

/// When the caller must send [`Event::Tick`], if at all.
pub fn deadline(state: &Hover) -> Option<Millis> {
    match state {
        Hover::Waiting { at, .. } | Hover::Leaving { at, .. } => Some(*at),
        Hover::Idle | Hover::Shown { .. } => None,
    }
}

/// The app whose cards are (or are about to be) wanted.
pub fn app_of(state: &Hover) -> Option<&AppId> {
    match state {
        Hover::Idle => None,
        Hover::Waiting { app, .. } | Hover::Shown { app } | Hover::Leaving { app, .. } => Some(app),
    }
}

/// One card: a window of the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub window: WindowId,
    pub title: String,
    /// The desktop the window is on, by name; `None` for a window on every desktop.
    pub desktop: Option<String>,
    pub minimized: bool,
    pub focused: bool,
}

/// The cards for an app: its listed windows in the order the taskbar groups them.
pub fn cards(windows: &[WindowId], list: &WindowList, desktops: &Desktops) -> Vec<Card> {
    windows
        .iter()
        .filter_map(|id| list.get(*id))
        .filter(|w| !w.state.skip_taskbar)
        .map(|w| card(&w, desktops))
        .collect()
}

fn card(w: &Window, desktops: &Desktops) -> Card {
    let desktop = match (w.desktops.len(), w.desktops.iter().next()) {
        (1, Some(d)) => desktops
            .ordered()
            .into_iter()
            .find(|x| x.id == *d)
            .map(|x| x.name.clone()),
        _ => None,
    };
    Card {
        window: w.id,
        title: if w.title.is_empty() {
            w.app.as_str().to_owned()
        } else {
            w.title.clone()
        },
        desktop,
        minimized: w.state.minimized,
        focused: w.state.active,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Epoch;

    fn app(s: &str) -> AppId {
        AppId::new(s)
    }
    fn at(ms: u64) -> Millis {
        Millis(ms)
    }

    #[test]
    fn rests_then_shows() {
        let (s, c) = step(&Hover::Idle, &Event::Enter(app("a")), at(1000));
        assert_eq!(c, Command::None);
        assert_eq!(deadline(&s), Some(at(1350)));
        let (s, c) = step(&s, &Event::Tick, at(1200));
        assert_eq!((c, deadline(&s)), (Command::None, Some(at(1350))));
        let (s, c) = step(&s, &Event::Tick, at(1350));
        assert_eq!(c, Command::Show(app("a")));
        assert_eq!(s, Hover::Shown { app: app("a") });
        assert_eq!(deadline(&s), None);
    }

    #[test]
    fn leaving_early_shows_nothing() {
        let (s, _) = step(&Hover::Idle, &Event::Enter(app("a")), at(0));
        let (s, c) = step(&s, &Event::Leave, at(100));
        assert_eq!((s, c), (Hover::Idle, Command::None));
    }

    #[test]
    fn switching_icons_while_shown_is_immediate() {
        let shown = Hover::Shown { app: app("a") };
        let (s, c) = step(&shown, &Event::Enter(app("b")), at(5000));
        assert_eq!(c, Command::Show(app("b")));
        assert_eq!(s, Hover::Shown { app: app("b") });
        // The same icon again changes nothing.
        let (s2, c2) = step(&s, &Event::Enter(app("b")), at(5001));
        assert_eq!((s2, c2), (s, Command::None));
    }

    #[test]
    fn the_gap_between_icon_and_cards_is_crossable() {
        let shown = Hover::Shown { app: app("a") };
        let (s, _) = step(&shown, &Event::Leave, at(0));
        assert_eq!(deadline(&s), Some(at(200)));
        // The pointer reaches the cards in time: they stay.
        let (s, c) = step(&s, &Event::CardsEnter, at(120));
        assert_eq!((c, &s), (Command::None, &Hover::Shown { app: app("a") }));
        // Leaving the cards starts the grace again, and it can run out.
        let (s, _) = step(&s, &Event::CardsLeave, at(1000));
        let (s, c) = step(&s, &Event::Tick, at(1200));
        assert_eq!((s, c), (Hover::Idle, Command::Hide));
    }

    #[test]
    fn a_tick_before_the_grace_ends_does_not_hide() {
        let leaving = Hover::Leaving {
            app: app("a"),
            at: at(200),
        };
        let (s, c) = step(&leaving, &Event::Tick, at(150));
        assert_eq!((s, c), (leaving, Command::None));
    }

    #[test]
    fn a_click_hides() {
        let shown = Hover::Shown { app: app("a") };
        assert_eq!(
            step(&shown, &Event::Click, at(0)),
            (Hover::Idle, Command::Hide)
        );
        let (s, _) = step(&Hover::Idle, &Event::Enter(app("a")), at(0));
        assert_eq!(
            step(&s, &Event::Click, at(10)),
            (Hover::Idle, Command::None)
        );
    }

    #[test]
    fn cards_follow_the_windows() {
        use crate::{WindowEvent, WindowState};
        let mut list = WindowList::new();
        let ids = [1, 2, 3].map(|n| WindowId::new(Epoch::FIRST, n));
        for (i, id) in ids.iter().enumerate() {
            let mut w = Window::new(*id, app("konsole"));
            w.title = format!("shell {i}");
            if i == 2 {
                w.state = WindowState {
                    skip_taskbar: true,
                    ..WindowState::default()
                };
            }
            list.apply(WindowEvent::Opened(w));
        }
        let c = cards(&ids, &list, &Desktops::new());
        assert_eq!(c.len(), 2, "a window that skips the taskbar has no card");
        assert_eq!(c[1].title, "shell 1");
        assert_eq!(c[0].desktop, None);
    }
}
