//! Exact inputs for the named mockups. Build fixture sessions through the same reducer as a window.

use crate::{Command, Event, State, Target, step};
use alder_view::{Dye, Monogram, Text};

/// A window with no tabs.
pub fn empty() -> State {
    State::default()
}

/// `16-terminal`: work/alder, work/hugo server (running), rust/cargo watch.
pub fn three_tabs() -> Option<State> {
    let work = Target::Grove {
        name: Text::new("work"),
        monogram: Monogram::new('U').ok()?,
        dye: Dye::Ochre,
    };
    let rust = Target::Grove {
        name: Text::new("rust"),
        monogram: Monogram::new('F').ok()?,
        dye: Dye::Slate,
    };
    let mut state = step(
        empty(),
        Event::TargetsChanged(vec![work.clone(), rust.clone()]),
    )
    .0;
    let mut first = None;
    for (target, title, running) in [
        (work.clone(), "alder", false),
        (work, "hugo server", true),
        (rust, "cargo watch", false),
    ] {
        let (next, Command::Start(id, _)) = step(state, Event::NewTab(target)) else {
            return None;
        };
        first.get_or_insert(id);
        state = step(next, Event::Title(id, Text::new(title))).0;
        if running {
            state = step(state, Event::CommandStarted(id)).0;
        }
    }
    Some(step(state, Event::FocusPane(first?)).0)
}

/// A fixture by name.
pub fn named(name: &str) -> Option<State> {
    match name {
        "empty" => Some(empty()),
        "three-tabs" => three_tabs(),
        _ => None,
    }
}
