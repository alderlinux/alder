use alder_config::areas::appearance::SCHEMA;
use alder_config::{ConfigStore, FakeConfig, Source, StoreError, Subscription};
use alder_view::{RowId, Tone, Trailing};
use proptest::prelude::*;

use crate::*;

fn page(state: &State) -> Appearance {
    match view(state).unwrap().body {
        Body::Appearance(page) => *page,
        Body::Displays(_)
        | Body::Sound(_)
        | Body::Power(_)
        | Body::Updates(_)
        | Body::About(_)
        | Body::Elsewhere(_)
        | Body::Empty(_) => {
            panic!("not the Appearance page")
        }
    }
}

/// What the page shows of the three writable controls.
fn shown(page: &Appearance) -> (Option<Style>, Option<String>, bool, String) {
    (
        page.styles.iter().find(|c| c.chosen).map(|c| c.style),
        page.accent
            .swatches
            .iter()
            .find(|s| s.chosen)
            .map(|s| s.accent.clone()),
        page.frost.on,
        page.wallpaper.value.as_str().to_owned(),
    )
}

fn run(state: State, event: Event) -> State {
    step(state, event).0
}

fn heard(store: &FakeConfig) -> State {
    run(State::new("/home/sam"), report(store))
}

#[test]
fn the_sidebar_is_the_mockups() {
    let v = view(&fixtures::appearance_light()).unwrap();
    let groups: Vec<Vec<&str>> = v
        .sidebar
        .sections()
        .iter()
        .map(|s| s.rows.iter().map(|r| r.title.as_str()).collect())
        .collect();
    assert_eq!(
        groups,
        [
            vec![
                "Network",
                "Bluetooth",
                "Sharing",
                "Displays",
                "Sound",
                "Printers",
                "Power"
            ],
            vec![
                "Appearance",
                "Desk & Taskbar",
                "Notifications",
                "Windows & Workspaces",
                "Keyboard",
                "Mouse & Touchpad"
            ],
            vec![
                "Apps",
                "Privacy & Security",
                "Accounts",
                "Backup",
                "System Updates",
                "Firmware",
                "About"
            ],
        ]
    );
    let counts: Vec<&Trailing> = v
        .sidebar
        .sections()
        .iter()
        .flat_map(|s| &s.rows)
        .map(|r| &r.trailing)
        .filter(|t| **t != Trailing::None)
        .collect();
    assert_eq!(counts, [&Trailing::Count(1)]);
    assert_eq!(v.sidebar.selected().map(|s| s.as_str()), Some("appearance"));
}

#[test]
fn every_page_can_be_selected_and_drawn() {
    for page in Page::GROUPS.into_iter().flatten().copied() {
        let state = run(fixtures::appearance_light(), Event::Select(page));
        let v = view(&state).unwrap();
        assert_eq!(v.title.as_str(), page.title());
        assert_eq!(Page::from_id(page.id()), Some(page));
        assert_eq!(
            matches!(v.body, Body::Appearance(_)),
            page == Page::Appearance
        );
    }
}

#[test]
fn the_light_and_dark_fixtures_are_13_and_13b() {
    let light = page(&fixtures::appearance_light());
    let dark = page(&fixtures::appearance_dark());
    assert_eq!(
        shown(&light),
        (
            Some(Style::Light),
            Some("copper".into()),
            true,
            "Fen, dawn and dusk".into()
        )
    );
    assert_eq!(
        shown(&dark),
        (
            Some(Style::Dark),
            Some("copper".into()),
            true,
            "Fen, dawn and dusk".into()
        )
    );
    for p in [&light, &dark] {
        assert!(p.banner.is_none() && !p.read_only);
        assert_eq!(p.wallpaper.value.as_str(), "Fen, dawn and dusk");
        assert_eq!(
            p.styles[2].note.as_ref().map(|n| n.as_str()),
            Some("Dark at 16:12")
        );
        let order: Vec<&str> = p
            .accent
            .swatches
            .iter()
            .map(|s| s.accent.as_str())
            .collect();
        assert_eq!(
            order,
            ["copper", "ochre", "moss", "fen", "heather", "clay", "slate"]
        );
    }
}

#[test]
fn every_named_fixture_exists() {
    for name in fixtures::NAMES {
        let state = fixtures::named(name).unwrap();
        assert!(view(&state).is_ok(), "{name}");
    }
    assert!(fixtures::named("empty").is_none());
}

#[test]
fn a_wrong_value_names_the_line_and_stays_usable() {
    let state = fixtures::appearance_error();
    let p = page(&state);
    let banner = p.banner.clone().unwrap();
    assert_eq!(banner.tone, Tone::Warn);
    assert_eq!(
        banner.title.as_str(),
        "appearance.toml has a mistake on line 3"
    );
    let detail = banner.detail.unwrap();
    assert_eq!(
        detail.as_str(),
        "\u{201c}orange\u{201d} is not an accent. Accents are copper, ochre, moss, fen, heather, \
         clay and slate. The accent stays copper and the rest of the file applies. Choose one here \
         to mend it."
    );
    assert!(!p.read_only);
    // Choosing the accent already shown still writes: that is how the file is mended.
    let (_, command) = step(state, Event::Choose(Change::Accent("copper".into())));
    assert_eq!(command, Command::Write(Change::Accent("copper".into())));

    // A non-accent unknown value also quotes the refused word in the banner.
    let store = FakeConfig::new();
    store.put(&SCHEMA, Source::User, "style = \"sepia\"\n");
    let detail = page(&heard(&store)).banner.unwrap().detail.unwrap();
    assert!(
        detail
            .as_str()
            .starts_with("\u{201c}sepia\u{201d} is not a valid style."),
        "{}",
        detail.as_str()
    );
}

#[test]
fn a_managed_or_unreadable_file_is_read_only_and_nothing_is_written() {
    for (state, tone, button) in [
        (
            fixtures::appearance_managed(),
            Tone::Neutral,
            "Show in Files",
        ),
        (
            fixtures::appearance_unreadable(),
            Tone::Danger,
            "Open in Editor",
        ),
    ] {
        let p = page(&state);
        let banner = p.banner.unwrap();
        assert!(p.read_only);
        assert_eq!(banner.tone, tone);
        assert_eq!(banner.actions[0].text.as_str(), button);
        for event in [
            Event::Choose(Change::Style(Style::Dark)),
            Event::Choose(Change::Frost(false)),
            Event::OpenWallpaperChooser,
            Event::OpenWallpaper,
        ] {
            let (next, cmd) = step(state.clone(), event);
            assert_eq!(cmd, Command::None);
            assert!(page(&next).wallpaper.chooser.is_none());
        }
    }
    let detail = page(&fixtures::appearance_managed()).banner.unwrap().detail;
    assert!(
        detail
            .unwrap()
            .as_str()
            .contains("a link to ~/dotfiles/alder/appearance.toml,")
    );
    assert_eq!(
        step(fixtures::appearance_managed(), Event::ShowInFiles).1,
        Command::ShowInFiles("/home/sam/dotfiles/alder/appearance.toml".into())
    );
    assert!(matches!(
        step(fixtures::appearance_unreadable(), Event::OpenInEditor).1,
        Command::OpenInEditor(path) if path.ends_with("appearance.toml")
    ));
}

#[test]
fn a_file_that_stops_parsing_keeps_what_was_shown() {
    let store = FakeConfig::new();
    store.put(
        &SCHEMA,
        Source::User,
        "style = \"dark\"\naccent = \"moss\"\n",
    );
    let before = heard(&store);
    store.put(&SCHEMA, Source::User, "a = = 1");
    let after = run(before.clone(), report(&store));
    assert_eq!(shown(&page(&after)), shown(&page(&before)));
    assert!(page(&after).read_only);
}

#[test]
fn a_store_that_refuses_as_managed_turns_the_page_read_only() {
    let store = FakeConfig::new();
    let state = heard(&store);
    store.manage(&SCHEMA);
    let (state, command) = step(state, Event::Choose(Change::Style(Style::Dark)));
    let Command::Write(change) = command else {
        panic!("{command:?}")
    };
    let answer = write(&store, &change);
    assert!(matches!(
        answer,
        Event::Wrote(_, Err(StoreError::Managed { .. }))
    ));
    let state = run(state, answer);
    let p = page(&state);
    assert!(p.read_only && p.pending.is_empty());
    assert_eq!(shown(&p).0, Some(Style::Light));
}

#[test]
fn a_failed_write_says_so_until_the_next_report() {
    let store = FakeConfig::new();
    store.fail_writes(true);
    let (state, _) = step(heard(&store), Event::Choose(Change::Frost(false)));
    let state = run(state, write(&store, &Change::Frost(false)));
    let p = page(&state);
    assert_eq!(
        p.banner.unwrap().title.as_str(),
        "appearance.toml could not be saved"
    );
    assert!(p.frost.on && p.pending.is_empty());
    assert!(page(&run(state, report(&store))).banner.is_none());
}

#[test]
fn a_change_is_pending_until_the_store_reports_it() {
    let store = FakeConfig::new();
    let change = Change::Accent("fen".into());
    let (state, command) = step(heard(&store), Event::Choose(change.clone()));
    assert_eq!(command, Command::Write(change.clone()));
    assert_eq!(state.pending(Control::Accent), Some(&change));
    let (state, command) = step(state, write(&store, &change));
    assert_eq!(command, Command::Read);
    assert_eq!(page(&state).pending, [Control::Accent]);
    assert_eq!(shown(&page(&state)).1, Some("copper".into()));
    let state = run(state, report(&store));
    assert!(page(&state).pending.is_empty());
    assert_eq!(shown(&page(&state)).1, Some("fen".into()));
}

#[test]
fn choosing_what_is_already_in_force_does_not_wait_for_ever() {
    // The file gains `frost = true`, which is the default, so the store announces nothing.
    let store = FakeConfig::new();
    let change = Change::Frost(true);
    let (state, _) = step(heard(&store), Event::Choose(change.clone()));
    let (state, command) = step(state, write(&store, &change));
    assert_eq!(command, Command::Read);
    assert!(page(&run(state, report(&store))).pending.is_empty());
}

#[test]
fn nothing_is_written_before_the_store_is_heard_or_for_an_unknown_accent() {
    let early = step(State::default(), Event::Choose(Change::Frost(false))).1;
    assert_eq!(early, Command::None);
    let unknown = step(
        fixtures::appearance_light(),
        Event::Choose(Change::Accent("orange".into())),
    );
    assert_eq!(unknown.1, Command::None);
}

#[test]
fn choosing_fen_empties_a_picture_of_ones_own_and_keeps_the_comments() {
    let store = FakeConfig::new();
    store.put(
        &SCHEMA,
        Source::User,
        "# mine\nunknown = 1\n[wallpaper]\nfile = \"/home/sam/a.png\" # the lake\n",
    );
    let state = heard(&store);
    assert_eq!(shown(&page(&state)).3, "a.png");
    let change = Change::Wallpaper(Wallpaper::Night);
    let (state, command) = step(state, Event::Choose(change.clone()));
    assert_eq!(command, Command::Write(change.clone()));
    let state = run(state, write(&store, &change));
    let state = run(state, report(&store));
    assert_eq!(shown(&page(&state)).3, "Fen, night");
    assert!(page(&state).wallpaper.items.iter().any(|i| i.chosen));
    let text = store.text(&SCHEMA, Source::User).unwrap();
    for kept in ["# mine", "unknown = 1", "# the lake"] {
        assert!(text.contains(kept), "{text}");
    }
}

#[test]
fn a_picture_needs_a_whole_path() {
    let relative = Change::Wallpaper(Wallpaper::File("a.png".into()));
    let (_, command) = step(fixtures::appearance_light(), Event::Choose(relative));
    assert_eq!(command, Command::None);
}

#[test]
fn wallpaper_chooser_fixtures_match_13w_and_13x() {
    // 13w: light, Follows the day chosen, no own picture, no footer note.
    let w = page(&fixtures::wallpaper());
    let chooser = w.wallpaper.chooser.as_ref().expect("13w chooser open");
    assert_eq!(chooser.title.as_str(), "Wallpaper");
    assert_eq!(chooser.fen_heading.as_str(), "Fen");
    assert_eq!(chooser.own_heading.as_str(), "Your picture");
    assert_eq!(chooser.choose.as_str(), "Choose a picture\u{2026}");
    assert_eq!(chooser.done.as_str(), "Done");
    assert!(chooser.own.is_none());
    assert!(chooser.note.is_none());
    let titles: Vec<&str> = w.wallpaper.items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(titles, ["Follows the day", "Dawn", "Dusk", "Night"]);
    let previews: Vec<WallpaperPreview> = w.wallpaper.items.iter().map(|i| i.preview).collect();
    assert_eq!(
        previews,
        [
            WallpaperPreview::Split,
            WallpaperPreview::Dawn,
            WallpaperPreview::Dusk,
            WallpaperPreview::Night,
        ]
    );
    let chosen: Vec<bool> = w.wallpaper.items.iter().map(|i| i.chosen).collect();
    assert_eq!(chosen, [true, false, false, false]);

    // 13x: dark, own picture harbour.jpg ringed and checked, footer note present.
    let x = page(&fixtures::wallpaper_own_dark());
    assert_eq!(x.wallpaper.value.as_str(), "harbour.jpg");
    assert!(x.wallpaper.items.iter().all(|i| !i.chosen));
    let chooser = x.wallpaper.chooser.as_ref().expect("13x chooser open");
    let own = chooser.own.as_ref().expect("13x shows own picture tile");
    assert_eq!(own.path, "/home/sam/Pictures/harbour.jpg");
    assert_eq!(own.name.as_str(), "harbour.jpg");
    assert!(own.chosen);
    assert_eq!(
        chooser.note.as_ref().map(|n| n.as_str()),
        Some("Choose a Fen picture to go back.")
    );
}

#[test]
fn wallpaper_chooser_applies_immediately_stays_open_and_switches_back_to_fen() {
    let store = FakeConfig::new();
    let state = heard(&store);
    assert!(page(&state).wallpaper.chooser.is_none());

    // Opening the chooser shows Fen's four tiles.
    let (state, cmd) = step(state, Event::OpenWallpaperChooser);
    assert_eq!(cmd, Command::None);
    assert!(page(&state).wallpaper.chooser.is_some());

    // Choosing a picture of one's own keeps the dialog open and persists to appearance.toml.
    let pick = Change::Wallpaper(Wallpaper::File("/home/sam/Pictures/harbour.jpg".into()));
    let (state, cmd) = step(state, Event::Choose(pick.clone()));
    assert_eq!(cmd, Command::Write(pick.clone()));
    assert!(page(&state).wallpaper.chooser.is_some());
    let state = run(state, write(&store, &pick));
    let state = run(state, report(&store));
    let p = page(&state);
    assert_eq!(p.wallpaper.value.as_str(), "harbour.jpg");
    let chooser = p.wallpaper.chooser.as_ref().expect("chooser stays open");
    assert!(chooser.own.is_some());
    assert_eq!(
        chooser.note.as_ref().map(|n| n.as_str()),
        Some("Choose a Fen picture to go back.")
    );

    // One-click switch back to Fen (Automatic) clears wallpaper.file and keeps dialog open.
    let back = Change::Wallpaper(Wallpaper::Automatic);
    let (state, cmd) = step(state, Event::Choose(back.clone()));
    assert_eq!(cmd, Command::Write(back.clone()));
    let state = run(state, write(&store, &back));
    let state = run(state, report(&store));
    let p = page(&state);
    assert_eq!(p.wallpaper.value.as_str(), "Fen, dawn and dusk");
    assert!(p.wallpaper.items[0].chosen);
    let chooser = p.wallpaper.chooser.as_ref().expect("chooser still open");
    assert!(chooser.own.is_none());
    assert!(chooser.note.is_none());
    assert_eq!(
        store
            .get(&SCHEMA)
            .0
            .text(&alder_config::areas::appearance::WALLPAPER_FILE),
        ""
    );

    // Closing the dialog via Done/Escape clears chooser, leaving the choice intact.
    let (state, cmd) = step(state, Event::CloseWallpaperChooser);
    assert_eq!(cmd, Command::None);
    assert!(page(&state).wallpaper.chooser.is_none());
    assert_eq!(page(&state).wallpaper.value.as_str(), "Fen, dawn and dusk");

    // Leaving Appearance closes an open chooser.
    let state = run(state, Event::OpenWallpaperChooser);
    assert!(page(&state).wallpaper.chooser.is_some());
    let state = run(state, Event::Select(Page::About));
    let state = run(state, Event::Select(Page::Appearance));
    assert!(page(&state).wallpaper.chooser.is_none());
}

// The property: whatever is clicked, edited on disk or answered, and in whatever order, the page
// shows the last configuration the store reported.

#[derive(Clone, Debug)]
enum Act {
    Click(Change),
    OpenChooser,
    CloseChooser,
    Edit(&'static str),
    CarryOut,
    Deliver,
}

fn change() -> impl Strategy<Value = Change> {
    prop_oneof![
        prop::sample::select(Style::ALL.to_vec()).prop_map(Change::Style),
        prop::sample::select(vec!["copper", "moss", "slate"])
            .prop_map(|a| Change::Accent(a.to_owned())),
        any::<bool>().prop_map(Change::Frost),
        prop::sample::select(vec![
            Wallpaper::Automatic,
            Wallpaper::Dusk,
            Wallpaper::File("/home/sam/Pictures/lake.jpg".to_owned()),
        ])
        .prop_map(Change::Wallpaper),
    ]
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        change().prop_map(Act::Click),
        prop::sample::select(vec![
            "",
            "style = \"dark\"\n",
            "accent = \"orange\"\n",
            "frost = false\n",
            "[wallpaper]\nfile = \"/home/sam/a.png\"\n",
            "[wallpaper]\nmood = \"night\"\n",
            "a = = 1",
        ])
        .prop_map(Act::Edit),
        Just(Act::OpenChooser),
        Just(Act::CloseChooser),
        Just(Act::CarryOut),
        Just(Act::Deliver),
    ]
}

fn expected(report: &Report) -> (Option<Style>, Option<String>, bool, String) {
    use alder_config::areas::appearance as keys;
    let word = report.config.text(&keys::STYLE);
    (
        Style::ALL.into_iter().find(|s| s.word() == word),
        Some(keys::accent(&report.config)),
        keys::frost(&report.config),
        shown_name(&report.config),
    )
}

/// The wallpaper row's words, said again here from the file's two keys.
fn shown_name(config: &alder_config::Config) -> String {
    use alder_config::areas::appearance as keys;
    let file = config.text(&keys::WALLPAPER_FILE);
    if let Some(name) = std::path::Path::new(&file).file_name() {
        return name.to_string_lossy().into_owned();
    }
    match config.text(&keys::WALLPAPER_MOOD).as_str() {
        "dawn" => "Fen, dawn",
        "dusk" => "Fen, dusk",
        "night" => "Fen, night",
        _ => "Fen, dawn and dusk",
    }
    .to_owned()
}

fn deliver(state: State, last: &mut Report, updates: &Subscription, store: &FakeConfig) -> State {
    updates.drain().into_iter().fold(state, |state, update| {
        keep(
            last,
            Report {
                config: update.config,
                diagnostics: update.diagnostics,
                source: store.source(&SCHEMA),
            },
        );
        run(state, Event::Reported(last.clone()))
    })
}

/// What the page should show after `next`: a file that does not parse says nothing new.
fn keep(last: &mut Report, next: Report) {
    let broken = next
        .diagnostics
        .iter()
        .any(|d| matches!(d.reason, alder_config::Reason::Syntax(_)));
    let before = last.config.clone();
    *last = next;
    if broken {
        last.config = before;
    }
}

/// Does the writes asked for, and the reads their answers ask for.
fn carry_out(
    mut state: State,
    queue: &mut Vec<Change>,
    last: &mut Report,
    store: &FakeConfig,
) -> State {
    for change in queue.drain(..) {
        let (next, command) = step(state, write(store, &change));
        state = next;
        if command == Command::Read {
            let read = report(store);
            if let Event::Reported(report) = &read {
                keep(last, report.clone());
            }
            state = run(state, read);
        }
    }
    state
}

/// Runs the acts against a real store fake with `reduce` as the app's reducer. Errs at the first
/// moment the page shows something the store did not report.
fn play(acts: &[Act], reduce: fn(State, Event) -> (State, Command)) -> Result<(), TestCaseError> {
    let store = FakeConfig::new();
    let updates = store.watch(&SCHEMA);
    let first = report(&store);
    let Event::Reported(mut last) = first.clone() else {
        unreachable!("report answers with Reported")
    };
    let mut state = run(State::default(), first);
    let mut queue = Vec::new();
    for act in acts {
        match act {
            Act::Click(change) => {
                let (next, command) = reduce(state, Event::Choose(change.clone()));
                state = next;
                if let Command::Write(change) = command {
                    queue.push(change);
                }
            }
            Act::OpenChooser => {
                state = reduce(state, Event::OpenWallpaperChooser).0;
            }
            Act::CloseChooser => {
                state = reduce(state, Event::CloseWallpaperChooser).0;
            }
            Act::Edit(text) => store.put(&SCHEMA, Source::User, text),
            Act::CarryOut => state = carry_out(state, &mut queue, &mut last, &store),
            Act::Deliver => state = deliver(state, &mut last, &updates, &store),
        }
        prop_assert_eq!(shown(&page(&state)), expected(&last));
    }
    state = carry_out(state, &mut queue, &mut last, &store);
    state = deliver(state, &mut last, &updates, &store);
    prop_assert_eq!(shown(&page(&state)), expected(&last));
    prop_assert!(page(&state).pending.is_empty());
    Ok(())
}

/// The mutant: a reducer that draws the click before the store has answered.
fn optimistic(state: State, event: Event) -> (State, Command) {
    let clicked = match &event {
        Event::Choose(Change::Frost(on)) => Some(*on),
        _ => None,
    };
    let (mut state, command) = step(state, event);
    if let (Some(on), Some(report)) = (clicked, state.report.as_mut()) {
        let store = FakeConfig::new();
        store
            .set(&SCHEMA, Change::Frost(on).key(), Change::Frost(on).value())
            .unwrap();
        report.config = store.get(&SCHEMA).0;
    }
    (state, command)
}

proptest! {
    #[test]
    fn st1_shows_the_file(
        acts in prop::collection::vec(act(), 0..30)
    ) {
        play(&acts, step)?;
    }
}

#[test]
fn st1_the_property_catches_a_page_that_shows_the_click() {
    let acts = [Act::Click(Change::Frost(false))];
    assert!(play(&acts, step).is_ok());
    assert!(play(&acts, optimistic).is_err());
}

fn every_page() -> impl Iterator<Item = Page> {
    Page::GROUPS
        .into_iter()
        .flatten()
        .chain(&Page::UNLISTED)
        .copied()
}

#[test]
fn every_page_is_written_or_mapped_or_says_it_is_neither() {
    let nowhere: Vec<Page> = every_page()
        .filter(|p| matches!(p.home(), Home::Nowhere(_)))
        .collect();
    assert_eq!(
        nowhere,
        [
            Page::Sharing,
            Page::Printers,
            Page::DeskAndTaskbar,
            Page::Backup,
            Page::Firmware
        ],
        "a page leaves this list when it is written or KDE's module is in the image"
    );
    for page in every_page() {
        let (state, _) = step(fixtures::appearance_light(), Event::Select(page));
        let command = step(state.clone(), Event::OpenModule).1;
        match (page.home(), view(&state).unwrap().body) {
            (
                Home::Written,
                Body::Appearance(_)
                | Body::Displays(_)
                | Body::Sound(_)
                | Body::Power(_)
                | Body::Updates(_)
                | Body::About(_),
            ) => {
                assert_eq!(command, Command::None, "{page:?}");
            }
            (Home::Nowhere(meanwhile), Body::Empty(empty)) => {
                let body = empty.body.expect("an unwritten page says what to use");
                assert!(
                    body.as_str()
                        .starts_with("Alder hasn\u{2019}t written this page yet. ")
                );
                assert!(body.as_str().ends_with(meanwhile) && !meanwhile.is_empty());
                assert_eq!(command, Command::None, "{page:?}");
            }
            (Home::Module(module), Body::Elsewhere(row)) => {
                assert!(module.split(' ').all(|m| m.starts_with("kcm_")), "{module}");
                assert!(module.split(' ').all(|m| row.hint.as_str().contains(m)));
                assert_eq!(command, Command::OpenModule(page, module));
            }
            other => panic!("{page:?}: {other:?}"),
        }
    }
}

#[test]
fn displays_hosts_night_light_and_accepts_nightlight_door() {
    let args: Vec<std::ffi::OsString> = ["--page", "nightlight"]
        .into_iter()
        .map(std::ffi::OsString::from)
        .collect();
    let event = door::read(&args).unwrap();
    assert_eq!(event, Event::Select(Page::Displays));

    let (state, command) = step(fixtures::appearance_light(), event);
    assert_eq!(state.page(), Page::Displays);
    assert_eq!(command, Command::Displays(displays::DisplaysCommand::Read));
    let shown = view(&state).unwrap();
    assert_eq!(shown.title.as_str(), "Displays");
    assert_eq!(
        shown.sidebar.selected().map(RowId::as_str),
        Some(Page::Displays.id())
    );
    assert!(matches!(shown.body, Body::Displays(_)));

    // Display arrangement row opens kcm_kscreen.
    assert_eq!(
        step(
            state.clone(),
            Event::Displays(displays::DisplaysEvent::OpenKscreen)
        )
        .1,
        Command::OpenModule(Page::Displays, "kcm_kscreen")
    );
}

#[test]
fn a_module_that_will_not_start_says_so_until_the_page_is_left() {
    let state = run(
        fixtures::unwritten_page(),
        Event::ModuleFailed(Page::Network),
    );
    let hint = |state: &State| match view(state).unwrap().body {
        Body::Elsewhere(row) => row.hint.as_str().to_owned(),
        other => panic!("{other:?}"),
    };
    assert!(hint(&state).contains("could not be started"));
    let state = run(
        run(state, Event::Select(Page::Sound)),
        Event::Select(Page::Network),
    );
    assert_eq!(hint(&state), "Opens kcm_networkmanagement.");
}

#[test]
fn about_reads_the_machine_each_time_it_is_shown() {
    let (state, command) = step(fixtures::appearance_light(), Event::Select(Page::About));
    assert_eq!(command, Command::ReadMachine);
    let Body::About(bare) = view(&state).unwrap().body else {
        panic!("not About");
    };
    assert!(bare.facts.is_empty() && bare.title.as_str() == "Alder");
    let Body::About(page) = view(&fixtures::about()).unwrap().body else {
        panic!("not About");
    };
    assert_eq!(page.title.as_str(), "Alder 26.12.1");
    let facts: Vec<&str> = page.facts.iter().map(|f| f.value.as_str()).collect();
    assert_eq!(
        facts,
        ["Test laptop", "12 cores", "32 GB", "512 GB, 212 GB free"]
    );
}

#[test]
fn updates_door_and_fixtures_show_system_updates_page() {
    let args: Vec<std::ffi::OsString> = ["--page", "updates"]
        .into_iter()
        .map(std::ffi::OsString::from)
        .collect();
    let event = door::read(&args).unwrap();
    assert_eq!(event, Event::Select(Page::SystemUpdates));
    let (state, command) = step(fixtures::appearance_light(), event);
    assert_eq!(state.page(), Page::SystemUpdates);
    assert_eq!(command, Command::Updates(updates::UpdatesCommand::Refresh));
    assert!(matches!(view(&state).unwrap().body, Body::Updates(_)));

    let ready = view(&fixtures::updates_ready_dark()).unwrap();
    assert_eq!(ready.title.as_str(), "System Updates");
    assert!(matches!(ready.body, Body::Updates(_)));
    let badge = ready
        .sidebar
        .sections()
        .iter()
        .flat_map(|s| &s.rows)
        .find(|r| r.id.as_str() == "updates")
        .map(|r| &r.trailing);
    assert_eq!(badge, Some(&Trailing::Count(1)));

    let current = view(&fixtures::updates_up_to_date()).unwrap();
    let badge = current
        .sidebar
        .sections()
        .iter()
        .flat_map(|s| &s.rows)
        .find(|r| r.id.as_str() == "updates")
        .map(|r| &r.trailing);
    assert_eq!(badge, Some(&Trailing::None));
}
