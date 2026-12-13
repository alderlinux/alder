//! Exact inputs for the named mockups. Build fixture sessions through the same reducer as a window.

use crate::{Command, Event, State, Target, step};
use alder_view::Text;
use groves_core::{
    curated::Tile,
    fake::FakeGroves,
    port::{GroveInfo, Groves, Row},
};

/// A window with no tabs.
pub fn empty() -> State {
    State::default()
}

// The mockup draws distribution tiles rather than the live port's name initials.
fn menu_rows() -> Option<Vec<GroveInfo>> {
    let rows = [
        ("work", "ubuntu:26.04", "running", 'U'),
        ("rust", "fedora:45", "running", 'F'),
        ("sandbox", "arch:latest", "stopped", 'A'),
        ("data", "debian:13", "stopped", 'D'),
    ];
    rows.into_iter()
        .map(|(name, image, state, letter)| {
            let row = Row {
                name: name.into(),
                image: image.into(),
                state: state.into(),
                updates: -1,
                is_default: name == "work",
            };
            let mut info = GroveInfo::from_row(&row, std::path::Path::new("/Groves")).ok()?;
            info.monogram = letter;
            Some(info)
        })
        .collect()
}

/// `16c-terminal-new-tab`: the open chooser over the recorded tabs.
pub fn new_tab_menu() -> Option<State> {
    let mut state = recorded_tabs(menu_rows()?)?;
    for row in &mut state.groves {
        row.distribution = Some(Text::new(match row.info.name.as_str() {
            "work" => "Ubuntu 26.04",
            "rust" => "Fedora 45",
            "sandbox" => "Arch Linux",
            "data" => "Debian 13",
            _ => return None,
        }));
    }
    Some(state)
}

/// `16-terminal`: work/alder, work/hugo server (running), rust/cargo watch.
pub fn three_tabs() -> Option<State> {
    let mut rows: Vec<_> = menu_rows()?.into_iter().take(2).collect();
    // Keep 16's original recorded slate chip; 16c uses the port's Fedora dye.
    rows.iter_mut().find(|row| row.name.as_str() == "rust")?.dye = Tile::Slate;
    recorded_tabs(rows)
}

fn recorded_tabs(rows: Vec<GroveInfo>) -> Option<State> {
    let target = |name: &str| {
        rows.iter()
            .find(|g| g.name.as_str() == name)
            .and_then(Target::from_info)
    };
    let work = target("work")?;
    let rust = target("rust")?;
    let mut state = step(empty(), Event::TargetsChanged(rows)).0;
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

/// The unavailable service, through the same decision as a new live window.
pub fn host_only() -> Option<State> {
    let port = FakeGroves::unavailable();
    let (state, Command::Start(_, Target::Host)) =
        step(empty(), Event::DefaultRead(port.default_grove()))
    else {
        return None;
    };
    Some(state)
}

/// A fixture by name.
pub fn named(name: &str) -> Option<State> {
    match name {
        "empty" => Some(empty()),
        "three-tabs" => three_tabs(),
        "host-only" => host_only(),
        "new-tab-menu" => new_tab_menu(),
        _ => None,
    }
}

/// Output for the recorded sessions. These are bytes to feed to the grid,
/// never input to a shell. SGR indices select the backend's ANSI palette.
pub fn recording(tab: &crate::TabView) -> &'static str {
    if matches!(tab.target, alder_view::Chip::Tag { .. }) {
        return "\x1b[90m[\x1b[32mrowan@alder \x1b[34m~\x1b[90m]$\x1b[0m ";
    }
    match tab.title.as_str() {
        "alder" => ALDER,
        "hugo server" => "[rowan@work ~]$ hugo server\n",
        "cargo watch" => "[rowan@rust ~]$ cargo watch\n",
        _ => "",
    }
}

// The transcript of 16-terminal (terminal.js, session), without the gutter and hover UI.
macro_rules! prompt {
    () => {
        "\x1b[90m[\x1b[32mrowan@work \x1b[34malder\x1b[90m]$\x1b[0m "
    };
}
const ALDER: &str = concat!(
    prompt!(), "git pull --rebase
Updating 9ebf4bf..062df66
Fast-forward
 crates/alder-taskbar/src/preview.rs | 48 \x1b[32m+++++++++++++\x1b[31m------\x1b[0m
 design/v3.md                        | 15 \x1b[32m+++++++++++++++\x1b[0m
 2 files changed, 47 insertions(+), 16 deletions(-)
",
    prompt!(), "cargo test -p alder-taskbar
\x1b[1;32m   Compiling\x1b[0m alder-taskbar v0.3.0 (/home/rowan/Projects/alder/crates/alder-taskbar)
\x1b[1;31merror[E0308]\x1b[39m: mismatched types\x1b[0m
   \x1b[34m-->\x1b[0m crates/alder-taskbar/src/preview.rs:112:21
    \x1b[34m|\x1b[0m
\x1b[34m112 |\x1b[0m         let scale = card.width / thumb.width;
    \x1b[34m|\x1b[0m                     \x1b[1;31m^^^^^^^^^^^^^^^^^^^^^^^^^ expected `f64`, found `i32`\x1b[0m

\x1b[1;31merror\x1b[39m: could not compile `alder-taskbar` (lib test) due to 1 previous error\x1b[0m
",
    prompt!(), "cargo test -p alder-taskbar
\x1b[1;32m   Compiling\x1b[0m alder-taskbar v0.3.0 (/home/rowan/Projects/alder/crates/alder-taskbar)
\x1b[1;32m    Finished\x1b[0m `test` profile [unoptimized + debuginfo] target(s) in 6.12s
\x1b[1;32m     Running\x1b[0m unittests src/lib.rs
running 24 tests \x1b[90m… 21 passed\x1b[0m
test preview::tests::scale_fits_card ... \x1b[32mok\x1b[0m
test preview::tests::thumbnail_keeps_aspect ... \x1b[32mok\x1b[0m

test result: \x1b[32mok\x1b[0m. 24 passed; 0 failed; 0 ignored; finished in 0.18s
",
    prompt!(), "git commit -qam \"Preview: scale thumbnails in f64\" && git push
To github.com:alderlinux/alder.git
   062df66..4be1a07  \x1b[32mpreview-scale\x1b[0m -> \x1b[32mpreview-scale\x1b[0m
",
    prompt!(), "git log --oneline -4
\x1b[33m4be1a07 \x1b[90m(\x1b[1;36mHEAD -> \x1b[32mpreview-scale\x1b[0;90m, \x1b[1;31morigin/preview-scale\x1b[0;90m)\x1b[0m Preview: scale thumbnails in f64
\x1b[33m062df66 \x1b[90m(\x1b[1;31morigin/main\x1b[0;90m)\x1b[0m Draw Monitor, Alder's own system monitor (#289)
\x1b[33m9ebf4bf\x1b[0m Notification centre and calendar behind the clock (#177) (#280)
\x1b[33m0aead24\x1b[0m Default apps: Alder's own apps; Bazaar, Chrome and VS Code preinstalled
",
    prompt!(),
);
