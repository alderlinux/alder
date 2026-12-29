//! Exact inputs for the named mockups. Build fixture sessions through the same reducer as a window.

use crate::{Axis, Command, Event, Foreground, Share, State, Target, Tree, step};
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
    distributions(&mut state)?;
    Some(state)
}

fn distributions(state: &mut State) -> Option<()> {
    for row in &mut state.groves {
        row.distribution = Some(Text::new(match row.info.name.as_str() {
            "work" => "Ubuntu 26.04",
            "rust" => "Fedora 45",
            "sandbox" => "Arch Linux",
            "data" => "Debian 13",
            _ => return None,
        }));
    }
    Some(())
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

/// `16b-terminal-splits-dark`: rust beside rust over work, with a hidden completion.
pub fn three_splits() -> Option<State> {
    let mut state = step(empty(), Event::TargetsChanged(menu_rows()?)).0;
    distributions(&mut state)?;
    let target = |name: &str| {
        state
            .menu()
            .iter()
            .find(|row| row.info.name.as_str() == name)
            .map(|row| row.target.clone())
    };
    let rust = target("rust")?;
    let work = target("work")?;
    let Command::Start(left, _) = state.event(Event::NewTab(rust.clone())) else {
        return None;
    };
    let Command::Start(top, _) = state.event(Event::Split {
        pane: left,
        axis: Axis::Horizontal,
        target: rust.clone(),
    }) else {
        return None;
    };
    let Command::Start(bottom, _) = state.event(Event::Split {
        pane: top,
        axis: Axis::Vertical,
        target: work.clone(),
    }) else {
        return None;
    };
    let Tree::Split(divider, _, _) = state.tree(state.active?)? else {
        return None;
    };
    // The left pane has flex 1.32 and the right column flex 1 in 16b.
    state.event(Event::Resize(divider.id, Share::new(132, 232)?));
    for (pane, title, path) in [
        (left, "alder", "~/Projects/alder"),
        (top, "cargo watch", "~/Projects/alder/crates/snap"),
        (bottom, "hugo server", "~/Projects/site"),
    ] {
        state.event(Event::Title(pane, Text::new(title)));
        state.event(Event::Directory(pane, path.into()));
    }
    state.event(Event::CommandStarted(top));
    state.event(Event::CommandStarted(bottom));
    let Command::Start(release, _) = state.event(Event::NewTab(rust)) else {
        return None;
    };
    state.event(Event::Title(release, Text::new("release build")));
    state.event(Event::CommandStarted(release));
    let Command::Start(site, _) = state.event(Event::NewTab(work)) else {
        return None;
    };
    state.event(Event::Title(site, Text::new("site")));
    state.event(Event::FocusPane(left));
    state.event(Event::CommandFinished(release));
    Some(state)
}

/// 16b searches the focused clippy pane with the second result selected.
pub const SEARCH_OPEN: (&str, usize) = ("warning", 1);

/// `close-running`: alongside the five grids of `three-splits`, in display
/// order. Only the two sessions on the right have foreground jobs. This is
/// recorded evidence, independent of the titles, marks and replayed output.
pub const CLOSE_RUNNING: [Foreground; 5] = [
    Foreground::Idle,
    Foreground::Busy,
    Foreground::Busy,
    Foreground::Idle,
    Foreground::Idle,
];

/// A fixture by name.
pub fn named(name: &str) -> Option<State> {
    match name {
        "empty" => Some(empty()),
        "three-tabs" => three_tabs(),
        "three-splits" | "search-open" | "close-running" => three_splits(),
        "host-only" => host_only(),
        "new-tab-menu" => new_tab_menu(),
        _ => None,
    }
}

/// Output for the recorded sessions. These are bytes to feed to the grid,
/// never input to a shell. SGR indices select the backend's ANSI palette.
pub fn recording(pane: &crate::PaneView) -> &'static str {
    if matches!(pane.target, alder_view::Chip::Tag { .. }) {
        return "\x1b[90m[\x1b[32mtest@alder \x1b[34m~\x1b[90m]$\x1b[0m ";
    }
    match pane.title.as_str() {
        "alder" if pane.detail.as_str() == "~/Projects/alder" => CLIPPY,
        "cargo watch" if pane.detail.as_str() == "~/Projects/alder/crates/snap" => WATCH,
        "hugo server" if pane.detail.as_str() == "~/Projects/site" => HUGO,
        "alder" => ALDER,
        "hugo server" => "[test@work ~]$ hugo server\n",
        "cargo watch" => "[test@rust ~]$ cargo watch\n",
        _ => "",
    }
}

// The transcript of 16-terminal (terminal.js, session), without the gutter and hover UI.
macro_rules! prompt {
    () => {
        "\x1b[90m[\x1b[32mtest@work \x1b[34malder\x1b[90m]$\x1b[0m "
    };
}
const ALDER: &str = concat!(
    "\x1b]7;file://work/home/test/Groves/work/alder\x07",
    prompt!(), "git pull --rebase
Updating 9ebf4bf..062df66
Fast-forward
 crates/alder-taskbar/src/preview.rs | 48 \x1b[32m+++++++++++++\x1b[31m------\x1b[0m
 design/v3.md                        | 15 \x1b[32m+++++++++++++++\x1b[0m
 2 files changed, 47 insertions(+), 16 deletions(-)
",
    prompt!(), "cargo test -p alder-taskbar
\x1b[1;32m   Compiling\x1b[0m alder-taskbar v0.3.0 (/home/test/Projects/alder/crates/alder-taskbar)
\x1b[1;31merror[E0308]\x1b[39m: mismatched types\x1b[0m
   \x1b[34m-->\x1b[0m crates/alder-taskbar/src/preview.rs:112:21
    \x1b[34m|\x1b[0m
\x1b[34m112 |\x1b[0m         let scale = card.width / thumb.width;
    \x1b[34m|\x1b[0m                     \x1b[1;31m^^^^^^^^^^^^^^^^^^^^^^^^^ expected `f64`, found `i32`\x1b[0m

\x1b[1;31merror\x1b[39m: could not compile `alder-taskbar` (lib test) due to 1 previous error\x1b[0m
",
    prompt!(), "cargo test -p alder-taskbar
\x1b[1;32m   Compiling\x1b[0m alder-taskbar v0.3.0 (/home/test/Projects/alder/crates/alder-taskbar)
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

// Recorded pane output from 16b. Search, timing labels and gutter marks are not grid text.
const CLIPPY: &str = "\x1b[90m[\x1b[32mtest@rust \x1b[34malder\x1b[90m]$\x1b[0m cargo clippy --all-targets -p alder-shell-model
\x1b[1;32m    Checking\x1b[0m alder-shell-model v0.1.0 (crates/alder-shell-model)
\x1b[1;33mwarning\x1b[39m: this `if` has identical blocks\x1b[0m
   \x1b[34m-->\x1b[0m crates/alder-shell-model/src/model.rs:142:9
    \x1b[34m|\x1b[0m
\x1b[34m142 |\x1b[0m         if self.pinned.contains(&app) { order } else { order }
    \x1b[34m|\x1b[0m         \x1b[1;33m^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\x1b[0m
    \x1b[34m=\x1b[0m \x1b[1mhelp\x1b[0m: for further information visit https://rust-lang.github.io/rust-clippy/…

\x1b[1;33mwarning\x1b[39m: redundant clone\x1b[0m
   \x1b[34m-->\x1b[0m crates/alder-shell-model/src/props.rs:58:43
    \x1b[34m|\x1b[0m
\x1b[34m58  |\x1b[0m     let snapshot = history.last().cloned().clone();
    \x1b[34m|\x1b[0m                                           \x1b[1;33m^^^^^^^^\x1b[36m help: remove this\x1b[0m

\x1b[1;33mwarning\x1b[39m: `alder-shell-model` (lib) generated 2 warnings\x1b[0m
\x1b[1;32m    Finished\x1b[0m `dev` profile [unoptimized + debuginfo] target(s) in 9.38s
\x1b[90m[\x1b[32mtest@rust \x1b[34malder\x1b[90m]$\x1b[0m git diff --stat
 crates/alder-shell-model/src/model.rs | 6 \x1b[32m+++\x1b[31m---\x1b[0m
 1 file changed, 3 insertions(+), 3 deletions(-)
\x1b[90m[\x1b[32mtest@rust \x1b[34malder\x1b[90m]$\x1b[0m ";

const WATCH: &str = "\x1b[90m[\x1b[32mtest@rust \x1b[34msnap\x1b[90m]$\x1b[0m cargo watch -x test
\x1b[90m[Running 'cargo test']\x1b[0m
running 9 tests
\x1b[32m.........\x1b[0m
test result: \x1b[32mok\x1b[0m. 9 passed; 0 failed; finished in 0.07s
\x1b[90m[Finished running. Exit status: 0]\x1b[0m

\x1b[90m[Running 'cargo test']\x1b[0m
running 9 tests
\x1b[32m.........\x1b[0m
test result: \x1b[32mok\x1b[0m. 9 passed; 0 failed; finished in 0.06s
\x1b[90m[Finished running. Exit status: 0]\x1b[0m\x1b[?25l";

const HUGO: &str = "\x1b[90m[\x1b[32mtest@work \x1b[34msite\x1b[90m]$\x1b[0m hugo server
Watching for changes in ~/Projects/site/{content,layouts,static}
Built in 212 ms
Web Server is available at http://localhost:1313/
Press Ctrl+C to stop

Change detected, rebuilding site (#14).
\x1b[90m2026-12-10 20:11:42\x1b[0m Source changed /content/notes/terminal.md
Total in 38 ms\x1b[?25l";

/// Logical line counts and shell marks recorded alongside ALDER. Only this
/// fixture knows where its prompts are; live text is never parsed as a prompt.
pub fn three_tab_blocks() -> Option<Vec<(usize, crate::blocks::Block)>> {
    use crate::blocks::{Mark, NOTIFY_AFTER, Status};
    use std::time::Duration;
    let mut state = three_tabs()?;
    let id = state.focused()?;
    let mut clock = Duration::ZERO;
    let mut blocks = Vec::new();
    state.mark(id, Mark::Prompt, NOTIFY_AFTER);
    let marks = [(0, 1200), (101, 4100), (0, 6800), (0, 2300), (0, 100)];
    for (record, (code, ms)) in ALDER.split(prompt!()).skip(1).zip(marks) {
        state.mark(id, Mark::Start(clock), NOTIFY_AFTER);
        clock = clock.checked_add(Duration::from_millis(ms))?;
        let block = state.mark(
            id,
            Mark::End {
                at: clock,
                status: Some(Status(code)),
                prompt: true,
            },
            NOTIFY_AFTER,
        )?;
        blocks.push((record.lines().count(), block));
    }
    Some(blocks)
}

/// Recorded catalogue for the diagnostic in 16. Never consult the real desk.
pub fn path_apps() -> alder_apps::open::Snapshot {
    use alder_apps::{AppEntry, door::DoorApp};
    alder_apps::open::Snapshot {
        apps: vec![AppEntry::new(DoorApp::Editor.app_id(), "Editor")],
        ..Default::default()
    }
}

/// Recorded catalogue with a host web browser (`x-scheme-handler/https`). Never consult the real desk.
pub fn browser_apps() -> alder_apps::open::Snapshot {
    let desktop = "[Desktop Entry]\nType=Application\nName=Browser\nExec=browser %u\nMimeType=x-scheme-handler/https;\n";
    let apps = alder_apps::parse_entry("org.alder.Browser", desktop)
        .into_iter()
        .collect();
    alder_apps::open::Snapshot {
        apps,
        ..Default::default()
    }
}
