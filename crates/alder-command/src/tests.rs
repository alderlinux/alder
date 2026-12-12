use alder_view::{ActionId, Label, Lead, PaletteEntry, Text};
use proptest::prelude::*;

use super::*;

fn id(s: &str) -> CommandId {
    CommandId::new(s).unwrap()
}
fn ctx(s: &str) -> Context {
    Context::new(s).unwrap()
}
fn chord(s: &str) -> Chord {
    Chord::parse(s).unwrap()
}
fn cmd(i: &str, title: &str, c: &str, chord_text: Option<&str>) -> Command {
    let command = Command::new(id(i), title, ctx(c)).unwrap();
    match chord_text {
        Some(t) => command.with_chord(chord(t)),
        None => command,
    }
}

// ---------- chords ----------

#[test]
fn chords_parse_and_format_canonically() {
    for (input, canon) in [
        ("Ctrl+Shift+P", "Ctrl+Shift+P"),
        ("shift+ctrl+p", "Ctrl+Shift+P"),
        ("CONTROL+alt+delete", "Ctrl+Alt+Delete"),
        ("Super+Return", "Super+Enter"),
        ("escape", "Esc"),
        ("f12", "F12"),
        ("Ctrl+Plus", "Ctrl+Plus"),
        ("Alt+Left", "Alt+Left"),
        ("7", "7"),
    ] {
        assert_eq!(chord(input).to_string(), canon, "{input}");
    }
    assert_eq!(chord("shift+ctrl+p"), chord("Ctrl+Shift+P"));
}

#[test]
fn chords_refuse_what_is_not_a_chord() {
    assert_eq!(Chord::parse(""), Err(ChordError::Empty));
    assert_eq!(Chord::parse("Ctrl+"), Err(ChordError::NoKey));
    assert_eq!(Chord::parse("Ctrl+Shift"), Err(ChordError::NoKey));
    assert_eq!(
        Chord::parse("Ctrl+Ctrl+P"),
        Err(ChordError::DuplicateModifier("Ctrl".into()))
    );
    assert_eq!(
        Chord::parse("Ctrl+P+Shift"),
        Err(ChordError::NotAModifier("P".into()))
    );
    assert_eq!(
        Chord::parse("Ctrl+Hyper"),
        Err(ChordError::UnknownKey("Hyper".into()))
    );
    assert_eq!(Chord::parse("F0"), Err(ChordError::UnknownKey("F0".into())));
    assert_eq!(
        Chord::parse("F25"),
        Err(ChordError::UnknownKey("F25".into()))
    );
    assert_eq!(
        Chord::parse("F05"),
        Err(ChordError::UnknownKey("F05".into()))
    );
    assert_eq!(Chord::parse("Ctrl++"), Err(ChordError::NoKey));
}

#[test]
fn a_chord_is_shown_as_keycaps() {
    let caps: Vec<String> = chord("ctrl+shift+p")
        .keycaps()
        .unwrap()
        .iter()
        .map(|k| k.as_str().to_string())
        .collect();
    assert_eq!(caps, ["Ctrl", "Shift", "P"]);
}

fn arb_chord() -> impl Strategy<Value = Chord> {
    (
        proptest::collection::btree_set(
            prop_oneof![Just("Ctrl"), Just("Alt"), Just("Shift"), Just("Super")],
            0..=4,
        ),
        prop_oneof![
            "[A-Z0-9]".prop_map(String::from),
            (1u8..=24).prop_map(|n| format!("F{n}")),
            Just("PageDown".to_string()),
            Just("Enter".to_string()),
            Just("Plus".to_string()),
        ],
    )
        .prop_map(|(mods, key)| {
            let mut parts: Vec<String> = mods.into_iter().map(String::from).collect();
            parts.push(key);
            chord(&parts.join("+"))
        })
}

proptest! {
    #[test]
    fn chord_round_trips(c in arb_chord()) {
        prop_assert_eq!(Chord::parse(&c.to_string()), Ok(c));
    }
}

// ---------- ids, contexts, commands, tables ----------

#[test]
fn names_are_checked() {
    for bad in ["", "File.Save", "a b", "é"] {
        assert_eq!(
            CommandId::new(bad),
            Err(CommandError::BadCommandId),
            "{bad:?}"
        );
    }
    assert!(CommandId::new("view.zoom-in_2").is_ok());
    for bad in ["", "Editor", "a.b", "a b"] {
        assert_eq!(Context::new(bad), Err(CommandError::BadContext), "{bad:?}");
    }
    assert!(Context::new("text-view").is_ok());
}

#[test]
fn a_command_needs_a_title() {
    assert_eq!(
        Command::new(id("a"), "  ", ctx("app")),
        Err(CommandError::EmptyTitle)
    );
}

#[test]
fn a_table_refuses_a_duplicate_id_and_an_empty_app() {
    let dup = CommandTable::new(
        "x.App",
        vec![cmd("a", "A", "app", None), cmd("a", "B", "app", None)],
    );
    assert_eq!(dup, Err(CommandError::DuplicateCommand(id("a"))));
    assert_eq!(CommandTable::new(" ", vec![]), Err(CommandError::EmptyApp));
}

#[test]
fn a_table_refuses_two_enabled_commands_on_one_chord_in_one_context() {
    let t = CommandTable::new(
        "x.App",
        vec![
            cmd("a", "A", "app", Some("Ctrl+K")),
            cmd("b", "B", "app", Some("ctrl+k")),
        ],
    );
    assert!(
        matches!(t, Err(CommandError::Ambiguous { first, second, .. })
        if first == id("a") && second == id("b"))
    );
}

#[test]
fn a_chord_may_repeat_across_contexts_and_for_a_disabled_command() {
    let t = CommandTable::new(
        "x.App",
        vec![
            cmd("a", "A", "app", Some("Ctrl+K")),
            cmd("b", "B", "editor", Some("Ctrl+K")),
            cmd("c", "C", "app", Some("Ctrl+K")).disabled(),
        ],
    );
    assert!(t.is_ok());
}

// ---------- the keymap (KB1, KB2) ----------

fn files() -> Keymap {
    let t = CommandTable::new(
        "dev.alderlinux.Files",
        vec![
            cmd("file.new", "New window", "app", Some("Ctrl+N")),
            cmd("folder.new", "New folder", "app", Some("Ctrl+Shift+N")),
            cmd("view.list", "List view", "app", Some("Ctrl+2")),
            cmd("view.grid", "Grid view", "app", None),
            cmd("name.edit", "Rename", "list", Some("F2")),
            cmd("name.undo", "Undo rename", "list", Some("Ctrl+Z")).disabled(),
            cmd("palette.close", "Close palette", "palette", Some("Esc")),
        ],
    );
    Keymap::new(t.unwrap(), []).unwrap()
}

#[test]
fn an_override_that_collides_names_the_command_in_the_way() {
    let k = files();
    let err = k
        .with_override(&id("view.grid"), Some(chord("ctrl+2")))
        .unwrap_err();
    assert_eq!(
        err,
        CommandError::InTheWay {
            command: id("view.grid"),
            chord: chord("Ctrl+2"),
            context: ctx("app"),
            in_the_way: id("view.list")
        }
    );
    assert!(err.to_string().contains("view.list"));
    assert_eq!(
        k.chord_of(&id("view.grid")),
        None,
        "a refused override changes nothing"
    );
}

#[test]
fn an_override_may_use_a_chord_freed_by_unbinding_or_held_by_a_disabled_command() {
    let k = files();
    let k = k.with_override(&id("view.list"), None).unwrap();
    let k = k
        .with_override(&id("view.grid"), Some(chord("Ctrl+2")))
        .unwrap();
    assert_eq!(k.chord_of(&id("view.grid")), Some(&chord("Ctrl+2")));
    assert_eq!(k.chord_of(&id("view.list")), None);
    let k = k
        .with_override(&id("name.edit"), Some(chord("Ctrl+Z")))
        .unwrap();
    assert_eq!(k.chord_of(&id("name.edit")), Some(&chord("Ctrl+Z")));
}

#[test]
fn reset_restores_the_default_or_is_refused_like_any_override() {
    let k = files()
        .with_override(&id("view.list"), Some(chord("Ctrl+3")))
        .unwrap();
    let k = k
        .with_override(&id("view.grid"), Some(chord("Ctrl+2")))
        .unwrap();
    assert!(matches!(
        k.reset(&id("view.list")),
        Err(CommandError::InTheWay { in_the_way, .. }) if in_the_way == id("view.grid")
    ));
    let k = k
        .reset(&id("view.grid"))
        .unwrap()
        .reset(&id("view.list"))
        .unwrap();
    assert_eq!(k, files());
}

#[test]
fn unknown_commands_are_refused() {
    assert_eq!(
        files().with_override(&id("nope"), None),
        Err(CommandError::UnknownCommand(id("nope")))
    );
    assert_eq!(
        Keymap::new(files().table().clone(), [(id("nope"), None)]),
        Err(CommandError::UnknownCommand(id("nope")))
    );
}

#[test]
fn a_stored_set_of_overrides_that_collides_is_refused_whole() {
    let r = Keymap::new(
        files().table().clone(),
        [(id("view.grid"), Some(chord("Ctrl+2")))],
    );
    assert!(matches!(r, Err(CommandError::Ambiguous { .. })));
}

#[test]
fn a_chord_runs_the_innermost_context_first() {
    let k = files();
    let k = k
        .with_override(&id("name.edit"), Some(chord("Ctrl+N")))
        .unwrap();
    let c = chord("ctrl+n");
    assert_eq!(
        k.resolve(&[ctx("list"), ctx("app")], &c),
        Some(&id("name.edit"))
    );
    assert_eq!(
        k.resolve(&[ctx("app"), ctx("list")], &c),
        Some(&id("file.new"))
    );
    assert_eq!(k.resolve(&[ctx("palette")], &c), None);
    assert_eq!(
        k.resolve(&[ctx("list"), ctx("app")], &chord("Ctrl+Z")),
        None,
        "disabled"
    );
    assert_eq!(k.resolve(&[], &c), None);
}

#[test]
fn the_palette_lists_enabled_commands_with_their_chords() {
    let entries = files().palette().unwrap();
    let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "file.new",
            "folder.new",
            "view.list",
            "view.grid",
            "name.edit",
            "palette.close"
        ]
    );
    let new_folder = entries
        .iter()
        .find(|e| e.id.as_str() == "folder.new")
        .unwrap();
    let caps: Vec<&str> = new_folder.keys.iter().map(|k| k.as_str()).collect();
    assert_eq!(caps, ["Ctrl", "Shift", "N"]);
    assert!(
        entries
            .iter()
            .find(|e| e.id.as_str() == "view.grid")
            .unwrap()
            .keys
            .is_empty()
    );
}

/// A random table: few commands, few chords and contexts, so clashes are common.
fn arb_table() -> impl Strategy<Value = CommandTable> {
    let one = (
        prop_oneof![Just("app"), Just("editor")],
        proptest::option::of(prop_oneof![
            Just("Ctrl+A"),
            Just("Ctrl+B"),
            Just("F2"),
            Just("Esc")
        ]),
        any::<bool>(),
    );
    proptest::collection::vec(one, 0..8).prop_filter_map("ambiguous", |v| {
        let cmds = v
            .into_iter()
            .enumerate()
            .map(|(i, (c, ch, on))| {
                let command = cmd(&format!("c{i}"), &format!("Command {i}"), c, ch);
                if on { command } else { command.disabled() }
            })
            .collect();
        CommandTable::new("x.App", cmds).ok()
    })
}

fn assert_unambiguous(k: &Keymap) {
    let mut seen = std::collections::BTreeSet::new();
    for c in k.table().commands().iter().filter(|c| c.enabled()) {
        if let Some(ch) = k.chord_of(c.id()) {
            assert!(seen.insert((c.context().clone(), ch.clone())), "{ch} twice");
        }
    }
}

proptest! {
    /// KB1: no sequence of overrides leaves two enabled commands on one chord.
    #[test]
    fn kb1_no_ambiguous_chord(
        table in arb_table(),
        ops in proptest::collection::vec(
            (0usize..8, proptest::option::of(prop_oneof![Just("Ctrl+A"), Just("Ctrl+B"), Just("F2"), Just("Esc"), Just("F3")]), any::<bool>()),
            0..24),
    ) {
        let mut k = Keymap::new(table.clone(), []).unwrap();
        assert_unambiguous(&k);
        let n = table.commands().len();
        for (i, chord_text, reset) in ops {
            let Some(c) = table.commands().get(i % n.max(1)) else { break };
            let result = if reset { k.reset(c.id()) } else {
                k.with_override(c.id(), chord_text.map(chord))
            };
            match result {
                Ok(next) => { assert_unambiguous(&next); k = next; }
                Err(CommandError::InTheWay { chord: ch, context, in_the_way, command }) => {
                    // it names a real enabled command that really has the chord
                    let other = table.get(&in_the_way).unwrap();
                    prop_assert!(other.enabled() && other.context() == &context && command != in_the_way);
                    prop_assert_eq!(k.chord_of(&in_the_way), Some(&ch));
                }
                Err(e) => prop_assert!(false, "unexpected {e}"),
            }
        }
    }

    /// KB2: every enabled command is in the palette, and its keys are the chord that runs it.
    #[test]
    fn kb2_palette_is_complete(table in arb_table()) {
        let k = Keymap::new(table.clone(), []).unwrap();
        let entries = k.palette().unwrap();
        let enabled: Vec<&Command> = table.commands().iter().filter(|c| c.enabled()).collect();
        prop_assert_eq!(entries.len(), enabled.len());
        for (c, e) in enabled.iter().zip(&entries) {
            prop_assert_eq!(e.id.as_str(), c.id().as_str());
            match k.chord_of(c.id()) {
                None => prop_assert!(e.keys.is_empty()),
                Some(ch) => {
                    let shown = e.keys.iter().map(|k| k.as_str()).collect::<Vec<_>>().join("+");
                    let parsed = Chord::parse(&shown).unwrap();
                    prop_assert_eq!(&parsed, ch);
                    prop_assert_eq!(k.resolve(std::slice::from_ref(c.context()), &parsed), Some(c.id()));
                }
            }
        }
    }
}

// ---------- the file ----------

#[test]
fn the_command_file_round_trips() {
    let t = CommandTable::new(
        "dev.alderlinux.Files",
        vec![
            cmd("folder.new", "New folder", "app", Some("Ctrl+Shift+N"))
                .with_subtitle(Text::new("In the current folder"))
                .with_keywords(vec!["create".into(), "directory".into()]),
            cmd("view.grid", "Grid view", "app", None).disabled(),
        ],
    )
    .unwrap();
    let json = t.to_json().unwrap();
    assert_eq!(CommandTable::from_json(&json).unwrap(), t);
    assert!(json.contains("\"chord\": \"Ctrl+Shift+N\""));
    assert_eq!(json.matches("chord").count(), 1, "no chord, no key");
}

#[test]
fn the_documented_example_parses() {
    let text = r#"{ "app": "dev.alderlinux.Files", "version": 1, "commands": [ {
        "chord": "Ctrl+Shift+N", "context": "app", "enabled": true, "id": "folder.new",
        "keywords": ["create", "directory"], "subtitle": "In the current folder", "title": "New folder" } ] }"#;
    let t = CommandTable::from_json(text).unwrap();
    assert_eq!(t.commands().len(), 1);
    assert_eq!(t.commands()[0].chord(), Some(&chord("Ctrl+Shift+N")));
}

#[test]
fn a_bad_file_says_where() {
    for (text, needle) in [
        ("not json", "line 1"),
        (r#"{"version": 2, "app": "a", "commands": []}"#, "version"),
        (r#"{"version": 1, "commands": []}"#, "app"),
        (r#"{"version": 1, "app": "a"}"#, "commands"),
        (
            r#"{"version": 1, "app": "a", "commands": [{"id": "x"}]}"#,
            "commands[0].context",
        ),
        (
            r#"{"version": 1, "app": "a", "commands": [{"id":"x","context":"app","title":"X","keywords":[],"enabled":1}]}"#,
            "commands[0].enabled",
        ),
    ] {
        let err = CommandTable::from_json(text).unwrap_err();
        assert!(matches!(err, CommandError::Shape(_)), "{text}: {err}");
        assert!(err.to_string().contains(needle), "{text}: {err}");
    }
    let bad_chord = r#"{"version": 1, "app": "a", "commands": [{"id":"x","context":"app","title":"X","chord":"Ctrl+","keywords":[],"enabled":true}]}"#;
    assert_eq!(
        CommandTable::from_json(bad_chord),
        Err(CommandError::BadChord(ChordError::NoKey))
    );
}

// ---------- ranking (KB3) ----------

fn cand(i: &str, title: &str, sub: Option<&str>, kw: &[&str]) -> Candidate {
    Candidate {
        entry: PaletteEntry {
            id: ActionId::new(i).unwrap(),
            lead: Lead::None,
            title: Text::new(title),
            marks: alder_view::Marks::none(),
            subtitle: sub.map(Text::new),
            chip: None,
            keys: vec![],
            label: Label::new(title).unwrap(),
            enabled: true,
        },
        keywords: kw.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn corpus() -> Vec<Candidate> {
    vec![
        cand(
            "files",
            "Files",
            Some("Browse folders"),
            &["folder", "explorer"],
        ),
        cand("firefox", "Firefox", Some("Web browser"), &["internet"]),
        cand(
            "terminal",
            "Terminal",
            Some("Run commands"),
            &["shell", "console"],
        ),
        cand(
            "text",
            "Text Editor",
            Some("Write and edit text"),
            &["notepad"],
        ),
        cand(
            "settings",
            "Settings",
            Some("Appearance, network"),
            &["preferences"],
        ),
        cand("fonts", "Font Manager", None, &[]),
        cand(
            "system-monitor",
            "System Monitor",
            Some("Processes and performance"),
            &["task manager"],
        ),
        cand(
            "file-roller",
            "Archive Manager",
            Some("Open and extract files"),
            &[],
        ),
    ]
}

fn order(query: &str, c: &[Candidate]) -> Vec<String> {
    rank(query, c)
        .iter()
        .map(|c| c.entry.id.as_str().to_string())
        .collect()
}

/// The golden corpus: the launcher's rules (`score` in `alder-shell-model`), as orders.
#[test]
fn rank_golden_corpus() {
    let c = corpus();
    for (query, want) in [
        // an empty query matches all, by title
        (
            "",
            vec![
                "file-roller",
                "files",
                "firefox",
                "fonts",
                "settings",
                "system-monitor",
                "terminal",
                "text",
            ],
        ),
        // exact (1000) > prefix (800) > word prefix (600) > secondary (200)
        ("files", vec!["files", "file-roller"]),
        ("fi", vec!["files", "firefox", "file-roller"]),
        (
            "f",
            vec![
                "files",
                "firefox",
                "fonts",
                "file-roller",
                "settings",
                "system-monitor",
            ],
        ),
        // word prefix: "Monitor" in "System Monitor", "Manager" in two titles
        // "Manager" opens two titles; "task manager" and "Run commands" hold it too (200)
        (
            "man",
            vec!["file-roller", "fonts", "system-monitor", "terminal"],
        ),
        ("monitor", vec!["system-monitor"]),
        // contained text (400): "ext" inside "Text Editor"
        ("ext", vec!["text", "file-roller"]),
        // keyword and subtitle (200)
        ("shell", vec!["terminal"]),
        ("task manager", vec!["system-monitor"]),
        ("browse", vec!["files", "firefox"]),
        // subsequence (100) ranks below a prefix and a keyword hit
        ("tmnl", vec!["terminal"]),
        ("fe", vec!["settings", "files", "firefox", "fonts"]),
        // case and surrounding space do not matter
        ("  TERMINAL ", vec!["terminal"]),
        // nothing
        ("zzz", vec![]),
    ] {
        assert_eq!(order(query, &c), want, "query {query:?}");
    }
}

#[test]
fn an_exact_prefix_ranks_above_a_subsequence() {
    let c = vec![
        cand("a", "Calculator", None, &[]),      // c-a-l: prefix
        cand("b", "Clock and Alarm", None, &[]), // c..a..l: subsequence only
    ];
    let c: Vec<Candidate> = c.into_iter().collect();
    assert_eq!(order("cal", &c), ["a", "b"]);
    let mut s: Vec<u32> = c.iter().filter_map(|x| score("cal", x)).collect();
    s.sort_unstable();
    assert_eq!(s, [100, 800]);
}

#[test]
fn scores_are_the_launchers() {
    let c = cand("x", "Text Editor", Some("Write words"), &["notepad"]);
    for (q, want) in [
        ("text editor", Some(1000)),
        ("tex", Some(800)),
        ("edi", Some(600)),
        ("xt e", Some(400)),
        ("notepad", Some(200)),
        ("write", Some(200)),
        ("txe", Some(100)),
        ("q", None),
        ("", Some(0)),
    ] {
        assert_eq!(score(q, &c), want, "{q:?}");
    }
}

#[test]
fn search_unions_providers_and_limits() {
    struct Fixed(Vec<Candidate>);
    impl Provider for Fixed {
        fn candidates(&self) -> Result<Vec<Candidate>, CommandError> {
            Ok(self.0.clone())
        }
    }
    let a = Fixed(corpus().into_iter().take(2).collect());
    let b = Fixed(corpus().into_iter().skip(2).collect());
    let all = search("fi", &[&a, &b], 10).unwrap();
    assert_eq!(
        all.iter().map(|c| c.entry.id.as_str()).collect::<Vec<_>>(),
        ["files", "firefox", "file-roller"]
    );
    assert_eq!(search("fi", &[&a, &b], 1).unwrap().len(), 1);
    assert!(search("fi", &[], 5).unwrap().is_empty());
    assert!(search("fi", &[&a, &b], 0).unwrap().is_empty());
}

fn arb_candidates() -> impl Strategy<Value = Vec<Candidate>> {
    proptest::collection::vec(
        (
            "[a-c ]{0,6}",
            proptest::option::of("[a-c ]{0,6}"),
            proptest::collection::vec("[a-c]{0,3}", 0..3),
        ),
        0..10,
    )
    .prop_map(|v| {
        v.into_iter()
            .enumerate()
            .map(|(i, (title, sub, kw))| {
                let title = format!("t{title}");
                Candidate {
                    keywords: kw,
                    ..cand(&format!("id{i}"), &title, sub.as_deref(), &[])
                }
            })
            .collect()
    })
}

proptest! {
    /// KB3: the same query over the same candidates gives the same order, whatever order they come in.
    #[test]
    fn kb3_rank_is_a_function(
        cands in arb_candidates(),
        query in "[a-c ]{0,3}",
        seed in any::<u64>(),
    ) {
        let first = order(&query, &cands);
        prop_assert_eq!(&first, &order(&query, &cands));
        let mut shuffled = cands.clone();
        // a deterministic permutation from the seed
        let n = shuffled.len();
        for i in 0..n {
            let j = usize::try_from(seed.rotate_left(u32::try_from(i).unwrap()) % u64::try_from(n).unwrap()).unwrap();
            shuffled.swap(i, j);
        }
        prop_assert_eq!(first, order(&query, &shuffled));
    }

    /// Scores never rank a worse match above a better one.
    #[test]
    fn kb3_order_follows_score(cands in arb_candidates(), query in "[a-c]{0,3}") {
        let ranked = rank(&query, &cands);
        let scores: Vec<u32> = ranked.iter().map(|c| score(&query, c).unwrap()).collect();
        prop_assert!(scores.windows(2).all(|w| w[0] >= w[1]));
        prop_assert_eq!(ranked.len(), cands.iter().filter(|c| score(&query, c).is_some()).count());
    }
}

#[test]
fn marks_show_where_the_query_matched() {
    use crate::marks;
    assert_eq!(marks("pho", "Photos"), vec![(0, 3)]);
    assert_eq!(marks("pho", "My photos"), vec![(3, 6)]);
    assert_eq!(
        marks("ph", "Alpha Photos"),
        vec![(6, 8)],
        "a word start beats an inside match"
    );
    assert_eq!(
        marks("pts", "Photos"),
        vec![(0, 1), (3, 4), (5, 6)],
        "a subsequence marks each letter"
    );
    assert_eq!(marks("xyz", "Photos"), Vec::<(usize, usize)>::new());
    assert_eq!(marks("", "Photos"), Vec::<(usize, usize)>::new());
    assert_eq!(
        marks("é", "Café"),
        vec![(3, 5)],
        "ranges are byte ranges on character boundaries"
    );
}

#[test]
fn search_attaches_marks_to_the_title() {
    struct One(Vec<Candidate>);
    impl Provider for One {
        fn candidates(&self) -> Result<Vec<Candidate>, CommandError> {
            Ok(self.0.clone())
        }
    }
    let provider = One(vec![cand("a", "Photos", None, &[])]);
    let hits = crate::search("pho", &[&provider], 5).unwrap();
    assert_eq!(hits[0].entry.marks.ranges(), &[(0, 3)]);
}
