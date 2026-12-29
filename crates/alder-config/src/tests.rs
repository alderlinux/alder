use std::time::Duration;

use alder_fileops::Path;
use proptest::prelude::*;

use crate::conformance::{self, FAST, Fixture, NAME, SCHEMA, SIZE};
use crate::reload::{Command, Event, State, step};
use crate::write::{Facts, Link, WritePlan, plan};
use crate::*;

fn p(t: &str) -> Path {
    Path::parse(t).unwrap()
}

fn user(text: &str) -> Vec<Layer<'_>> {
    vec![Layer {
        source: Source::User,
        text,
    }]
}

// ---- generators ---------------------------------------------------------------------------

const LINES: &[&str] = &[
    "# a comment",
    "",
    "size = 3",
    "size = 99",
    "size = \"x\"",
    "size = 3.5",
    "name = \"n\" # trailing",
    "old_name = \"o\"",
    "[speed]",
    "fast = true",
    "fast = 3",
    "extra = 1",
    "sise = 2",
    "[other]",
    "x = = 1",
    "[[t]]",
    "when = 1979-05-27",
];

fn texts() -> impl Strategy<Value = String> {
    proptest::collection::vec(proptest::sample::select(LINES), 0..9).prop_map(|l| l.join("\n"))
}

fn any_text() -> impl Strategy<Value = String> {
    prop_oneof![texts(), any::<String>(), "[ -~\n]{0,60}"]
}

fn good_texts() -> impl Strategy<Value = String> {
    texts().prop_filter("parses", |t| syntax_problem(Source::User, t).is_none())
}

fn values() -> impl Strategy<Value = (Key, Value)> {
    prop_oneof![
        (1i64..=10).prop_map(|n| (conformance::SIZE, Value::Int(n))),
        "[a-z ]{0,8}".prop_map(|s| (conformance::NAME, Value::Text(s))),
        any::<bool>().prop_map(|b| (conformance::FAST, Value::Bool(b))),
    ]
}

// ---- CF1 resolve_total --------------------------------------------------------------------

type ResolveFn = fn(&Schema, &[Layer<'_>]) -> (Config, Vec<Diagnostic>);

/// Every key has a value its kind accepts, whatever the layers hold; and a valid value in the
/// highest layer wins over everything below.
fn cf1_holds(resolve: ResolveFn, a: &str, b: &str) -> bool {
    let layers = [
        Layer {
            source: Source::User,
            text: a,
        },
        Layer {
            source: Source::Image,
            text: b,
        },
    ];
    let (config, _) = resolve(&SCHEMA, &layers);
    let total = SCHEMA
        .keys
        .iter()
        .all(|k| k.kind.coerce(&config.value(k)).is_ok());
    let winner = {
        let top = format!("size = 7\n{a}");
        let applies = syntax_problem(Source::User, &top).is_none() && !a.contains("size");
        let layers = [
            Layer {
                source: Source::User,
                text: &top,
            },
            Layer {
                source: Source::Image,
                text: b,
            },
        ];
        !applies || resolve(&SCHEMA, &layers).0.int(&SIZE) == 7
    };
    total && winner
}

proptest! {
    #[test]
    fn cf1_resolve_total(a in any_text(), b in any_text()) {
        prop_assert!(cf1_holds(resolve, &a, &b));
    }
}

fn mutant_resolve_unchecked(schema: &Schema, layers: &[Layer<'_>]) -> (Config, Vec<Diagnostic>) {
    // Takes the top layer's raw `size` without checking it against the kind.
    let (mut config, d) = resolve(schema, layers);
    if let Some(l) = layers.first()
        && let Ok(doc) = l.text.parse::<toml_edit::DocumentMut>()
        && let Some(i) = doc.get("size").and_then(toml_edit::Item::as_integer)
    {
        config
            .values
            .insert("size".to_owned(), (Value::Int(i), Origin::Layer(l.source)));
    }
    (config, d)
}

#[test]
fn cf1_the_property_catches_an_unchecked_resolve() {
    assert!(cf1_holds(resolve, "size = 99", ""));
    assert!(!cf1_holds(mutant_resolve_unchecked, "size = 99", ""));
}

// ---- CF2 last_good ------------------------------------------------------------------------

type StepFn = fn(State, Event) -> (State, Vec<Command>);

/// A text that does not parse changes nothing and is reported with a line; a wrong value keeps
/// the value its key had.
fn cf2_holds(step: StepFn, good: &str, bad: &str) -> bool {
    let start = State::new(SCHEMA);
    let (s, _) = step(
        start,
        Event::Text {
            source: Source::User,
            text: good.to_owned(),
        },
    );
    let before = s.config().clone();
    let (s, cmds) = step(
        s,
        Event::Text {
            source: Source::User,
            text: bad.to_owned(),
        },
    );
    let broken = syntax_problem(Source::User, bad).is_some();
    let unchanged =
        *s.config() == before && !cmds.iter().any(|c| matches!(c, Command::Apply { .. }));
    let reported = cmds.iter().any(|c| {
        matches!(c, Command::Report(d) if d.iter().any(|d| matches!(d.reason, Reason::Syntax(_)) && d.line >= 1))
    });
    !broken || (unchanged && reported)
}

fn cf2_value_holds(step: StepFn) -> bool {
    let (s, _) = step(
        State::new(SCHEMA),
        Event::Text {
            source: Source::User,
            text: "size = 3\n".to_owned(),
        },
    );
    let (s, cmds) = step(
        s,
        Event::Text {
            source: Source::User,
            text: "size = 99\n".to_owned(),
        },
    );
    s.config().int(&SIZE) == 3
        && !cmds.iter().any(|c| matches!(c, Command::Apply { .. }))
        && cmds.iter().any(|c| matches!(c, Command::Report(_)))
}

proptest! {
    #[test]
    fn cf2_last_good(good in good_texts(), bad in any_text()) {
        prop_assert!(cf2_holds(step, &good, &bad));
    }
}

#[test]
fn cf2_a_wrong_value_keeps_the_last_good_one() {
    assert!(cf2_value_holds(step));
}

fn mutant_step_forgets(state: State, event: Event) -> (State, Vec<Command>) {
    // A text that does not parse is taken as "the file is gone".
    match event {
        Event::Text { source, text } if syntax_problem(source, &text).is_some() => {
            step(state, Event::Gone { source })
        }
        other => step(state, other),
    }
}

#[test]
fn cf2_the_property_catches_a_machine_that_forgets() {
    assert!(cf2_holds(step, "size = 3", "size = = 3"));
    assert!(!cf2_holds(mutant_step_forgets, "size = 3", "size = = 3"));
}

#[test]
fn cf2_the_machine_applies_only_what_changed() {
    let s = State::new(SCHEMA);
    let (s, c) = step(
        s,
        Event::Text {
            source: Source::User,
            text: "size = 4\n".into(),
        },
    );
    assert!(matches!(&c[..], [Command::Apply { changed, .. }] if changed == &["size"]));
    let (s, c) = step(
        s,
        Event::Text {
            source: Source::User,
            text: "# nothing new\nsize = 4\n".into(),
        },
    );
    assert!(c.is_empty(), "{c:?}");
    let (_, c) = step(
        s,
        Event::Gone {
            source: Source::User,
        },
    );
    assert!(matches!(&c[..], [Command::Apply { changed, .. }] if changed == &["size"]));
}

#[test]
fn cf2_the_machine_rewatches_only_a_new_chain() {
    let s = State::new(SCHEMA);
    let places = vec![p("/home/u/.config/alder"), p("/home/u/store/current")];
    let (s, c) = step(
        s,
        Event::Chain {
            places: places.clone(),
        },
    );
    assert_eq!(c, vec![Command::Rewatch(places.clone())]);
    let (_, c) = step(s, Event::Chain { places });
    assert!(c.is_empty());
}

// ---- CF3 edit_is_local --------------------------------------------------------------------

type EditFn = fn(&str, &Key, Value) -> Result<String, EditError>;

fn mentions(line: &str, key: &Key) -> bool {
    let name = key.path.rsplit('.').next().unwrap_or(key.path);
    let t = line.trim_start();
    t.starts_with(name) || key.earlier.iter().any(|e| t.starts_with(e))
}

/// The edit parses, reads back the value, and keeps every other line, in order.
fn cf3_holds(edit: EditFn, text: &str, key: &Key, value: &Value) -> bool {
    let Ok(out) = edit(text, key, value.clone()) else {
        return true;
    };
    let (config, _) = resolve(&SCHEMA, &user(&out));
    let reads_back = key.kind.coerce(value).is_ok_and(|v| config.value(key) == v);
    let mut rest = out.lines();
    // A comment travels with the key it belongs to when the key moves from an earlier name.
    let moves = key
        .earlier
        .iter()
        .any(|e| text.lines().any(|l| l.trim_start().starts_with(e)));
    let kept = text
        .lines()
        .filter(|l| !mentions(l, key) && !(moves && (l.starts_with('#') || l.is_empty())))
        .all(|l| rest.any(|o| o == l));
    reads_back && kept && syntax_problem(Source::User, &out).is_none()
}

proptest! {
    #[test]
    fn cf3_edit_is_local(text in good_texts(), (key, value) in values()) {
        prop_assert!(cf3_holds(edit, &text, &key, &value));
        // Setting the value a key has changes nothing.
        if let Ok(out) = edit(&text, &key, value.clone()) {
            prop_assert_eq!(edit(&out, &key, value).ok(), Some(out));
        }
    }
}

fn mutant_edit_rewrites(_text: &str, key: &Key, value: Value) -> Result<String, EditError> {
    // Writes the key into an empty document: everything else is lost.
    edit("", key, value)
}

#[test]
fn cf3_the_property_catches_an_edit_that_rewrites() {
    let text = "# mine\nname = \"a\"\n";
    assert!(cf3_holds(edit, text, &SIZE, &Value::Int(2)));
    assert!(!cf3_holds(
        mutant_edit_rewrites,
        text,
        &SIZE,
        &Value::Int(2)
    ));
}

#[test]
fn cf3_an_earlier_name_moves_to_the_current_one() {
    // Its comments go with it; everything else stays.
    let out = edit(
        "# k\nold_name = \"a\" # why\nsize = 3\n",
        &NAME,
        Value::text("b"),
    )
    .unwrap();
    assert_eq!(out, "size = 3\n# k\nname = \"b\" # why\n");
}

#[test]
fn cf3_a_key_in_a_table_is_edited_in_its_table() {
    let out = edit(
        "[speed]\n# c\nfast = false # why\n",
        &FAST,
        Value::Bool(true),
    )
    .unwrap();
    assert_eq!(out, "[speed]\n# c\nfast = true # why\n");
    let made = edit("", &FAST, Value::Bool(true)).unwrap();
    assert_eq!(made, "[speed]\nfast = true\n");
}

#[test]
fn cf3_a_refused_value_produces_nothing() {
    assert!(matches!(
        edit("", &SIZE, Value::Int(99)),
        Err(EditError::Rejected(Reason::OutOfRange { .. }))
    ));
    assert!(matches!(
        edit("size = = 1", &SIZE, Value::Int(2)),
        Err(EditError::Syntax { line: 1, .. })
    ));
    assert!(matches!(
        edit("speed = 1", &FAST, Value::Bool(true)),
        Err(EditError::NotATable(_))
    ));
}

// ---- CF4 unknown_kept ---------------------------------------------------------------------

#[test]
fn cf4_unknown_kept_is_reported_once_and_is_a_note() {
    let (_, d) = resolve(&SCHEMA, &user("sise = 2\n[other]\nx = 1\n"));
    assert_eq!(d.len(), 2, "{d:?}");
    assert!(d.iter().all(|d| d.severity() == Severity::Note));
    assert!(d.iter().any(|d| d.key.as_deref() == Some("other.x")));
}

fn cf4_holds(edit: EditFn, text: &str, key: &Key, value: &Value) -> bool {
    let Ok(out) = edit(text, key, value.clone()) else {
        return true;
    };
    let unknown = |t: &str| -> Vec<String> {
        resolve(&SCHEMA, &user(t))
            .1
            .into_iter()
            .filter(|d| matches!(d.reason, Reason::UnknownKey { .. }))
            .filter_map(|d| d.key)
            .collect()
    };
    let (before, after) = (unknown(text), unknown(&out));
    let once = after
        .iter()
        .all(|k| after.iter().filter(|x| *x == k).count() == 1);
    before.iter().all(|k| after.contains(k)) && once
}

proptest! {
    #[test]
    fn cf4_unknown_kept(text in good_texts(), (key, value) in values()) {
        prop_assert!(cf4_holds(edit, &text, &key, &value));
        let (_, d) = resolve(&SCHEMA, &user(&text));
        let notes = d.iter().filter(|d| matches!(d.reason, Reason::UnknownKey { .. }))
            .all(|d| d.severity() == Severity::Note);
        prop_assert!(notes);
    }
}

fn mutant_edit_drops_unknown(text: &str, key: &Key, value: Value) -> Result<String, EditError> {
    let out = edit(text, key, value)?;
    Ok(out
        .lines()
        .filter(|l| !l.starts_with("extra") && !l.starts_with("sise"))
        .map(|l| format!("{l}\n"))
        .collect())
}

#[test]
fn cf4_the_property_catches_an_edit_that_drops_unknown_keys() {
    let text = "extra = 1\n";
    assert!(cf4_holds(edit, text, &SIZE, &Value::Int(2)));
    assert!(!cf4_holds(
        mutant_edit_drops_unknown,
        text,
        &SIZE,
        &Value::Int(2)
    ));
}

// ---- CF5 link_never_replaced --------------------------------------------------------------

type PlanFn = fn(&Path, &[Link], &Path, &Facts) -> WritePlan;

fn chain(len: usize) -> Vec<Link> {
    (0..len)
        .map(|i| Link {
            link: p(&format!("/l/{i}")),
            target: p(&format!("/l/{}", i + 1)),
        })
        .collect()
}

/// No plan writes beside, creates over or removes a link; a link that cannot be written, or
/// leads nowhere, is reported managed.
fn cf5_holds(plan: PlanFn, len: usize, facts: Facts) -> bool {
    let file = p("/l/0");
    let target = p("/real/file");
    let links = chain(len);
    match plan(&file, &links, &target, &facts) {
        WritePlan::WriteBeside(t) => {
            !links.iter().any(|l| l.link == t)
                && (len == 0 || (t == target && !facts.dangling && facts.target_writable))
        }
        WritePlan::CreateFolderThenWrite(t) => {
            !links.iter().any(|l| l.link == t)
                && (len == 0
                    || (t == target
                        && !facts.dangling
                        && facts.target_writable
                        && facts.folder_writable))
        }
        WritePlan::Unwritable(_) => len == 0,
        WritePlan::Managed { link, .. } => len > 0 && link == file,
    }
}

fn mutant_plan_replaces_link(
    file: &Path,
    chain: &[Link],
    target: &Path,
    facts: &Facts,
) -> WritePlan {
    // An unwritable target is worked around by writing the file itself: a link is replaced.
    if !chain.is_empty() && !facts.target_writable {
        return WritePlan::WriteBeside(file.clone());
    }
    plan(file, chain, target, facts)
}

fn facts() -> impl Strategy<Value = Facts> {
    (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()).prop_map(|(a, b, c, d)| Facts {
        dangling: a,
        target_writable: b,
        folder_exists: c,
        folder_writable: d,
    })
}

proptest! {
    #[test]
    fn cf5_link_never_replaced(len in 0usize..6, f in facts()) {
        prop_assert!(cf5_holds(plan, len, f));
    }
}

#[test]
fn cf5_the_property_catches_a_plan_that_replaces_a_link() {
    let f = Facts {
        dangling: false,
        target_writable: false,
        folder_exists: true,
        folder_writable: true,
    };
    assert!(cf5_holds(plan, 2, f));
    assert!(!cf5_holds(mutant_plan_replaces_link, 2, f));
}

#[test]
fn cf5_the_plan_for_each_shape() {
    let all = Facts {
        dangling: false,
        target_writable: true,
        folder_exists: true,
        folder_writable: true,
    };
    let file = p("/h/alder/a.toml");
    let real = p("/store/a.toml");
    assert_eq!(
        plan(&file, &[], &file, &all),
        WritePlan::WriteBeside(file.clone())
    );
    let nothing = Facts {
        folder_exists: false,
        ..all
    };
    assert_eq!(
        plan(&file, &[], &file, &nothing),
        WritePlan::CreateFolderThenWrite(file.clone())
    );
    let ro = Facts {
        target_writable: false,
        ..all
    };
    assert_eq!(
        plan(&file, &[], &file, &ro),
        WritePlan::Unwritable(file.clone())
    );
    let link = [Link {
        link: file.clone(),
        target: real.clone(),
    }];
    assert_eq!(
        plan(&file, &link, &real, &all),
        WritePlan::WriteBeside(real.clone())
    );
    let managed = WritePlan::Managed {
        link: file.clone(),
        target: real.clone(),
    };
    assert_eq!(plan(&file, &link, &real, &ro), managed);
    let dangling = Facts {
        dangling: true,
        ..all
    };
    assert_eq!(plan(&file, &link, &real, &dangling), managed);
    let no_folder = Facts {
        folder_exists: false,
        ..all
    };
    assert_eq!(
        plan(&file, &link, &real, &no_folder),
        WritePlan::CreateFolderThenWrite(real.clone())
    );
    let no_folder_ro = Facts {
        folder_writable: false,
        ..no_folder
    };
    assert_eq!(plan(&file, &link, &real, &no_folder_ro), managed);
}

// ---- nothing panics -----------------------------------------------------------------------

proptest! {
    #[test]
    fn resolve_edit_and_step_never_panic_on_arbitrary_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..120)) {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let _ = resolve(&SCHEMA, &user(&text));
        let _ = edit(&text, &SIZE, Value::Int(2));
        let _ = unset(&text, &NAME);
        let (s, _) = step(State::new(SCHEMA), Event::Text { source: Source::User, text: text.clone() });
        let _ = step(s, Event::Text { source: Source::Admin, text });
    }

    #[test]
    fn resolve_edit_and_step_never_panic_on_toml_shaped_text(text in any_text(), (key, value) in values()) {
        let _ = resolve(&SCHEMA, &user(&text));
        let _ = edit(&text, &key, value);
        let _ = step(State::new(SCHEMA), Event::Text { source: Source::User, text });
    }
}

// ---- the layers and the diagnostics --------------------------------------------------------

#[test]
fn layers_resolve_highest_first_and_tables_merge() {
    let layers = [
        Layer {
            source: Source::User,
            text: "size = 2\n",
        },
        Layer {
            source: Source::Admin,
            text: "size = 3\nname = \"admin\"\n",
        },
        Layer {
            source: Source::Image,
            text: "name = \"image\"\n[speed]\nfast = true\n",
        },
    ];
    let (c, d) = resolve(&SCHEMA, &layers);
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(c.int(&SIZE), 2);
    assert_eq!(c.text(&NAME), "admin");
    assert!(c.bool(&FAST));
    assert_eq!(c.origin(&NAME), Origin::Layer(Source::Admin));
}

#[test]
fn a_wrong_value_falls_to_the_layer_below() {
    let layers = [
        Layer {
            source: Source::User,
            text: "size = 99\n",
        },
        Layer {
            source: Source::Image,
            text: "size = 6\n",
        },
    ];
    let (c, d) = resolve(&SCHEMA, &layers);
    assert_eq!(c.int(&SIZE), 6);
    assert_eq!(d.len(), 1);
    assert_eq!((d[0].line, d[0].column), (1, 8));
}

#[test]
fn a_wrong_kind_is_named() {
    let (c, d) = resolve(&SCHEMA, &user("size = \"big\"\nspeed.fast = 1\n"));
    assert_eq!(c.int(&SIZE), 5);
    assert!(
        d.iter()
            .all(|d| matches!(d.reason, Reason::WrongKind { .. }))
    );
    assert_eq!(d.len(), 2);
}

#[test]
fn the_appearance_area_has_its_defaults_and_its_words() {
    use crate::areas::appearance::*;
    let (c, d) = resolve(&SCHEMA, &user("style = \"dark\"\naccent = \"copper\"\n"));
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(style(&c), Style::Dark);
    assert_eq!(accent(&c), "copper");
    let (c, d) = resolve(&SCHEMA, &user("style = \"sepia\"\naccent = \"nope\"\n"));
    assert_eq!(style(&c), Style::Light);
    assert_eq!(accent(&c), default_accent());
    assert_eq!(d.len(), 2);
    assert!(
        SCHEMA
            .keys
            .iter()
            .all(|k| k.kind.coerce(&k.default_value()).is_ok())
    );
}

// ---- the fake against the suite -----------------------------------------------------------

struct Fixt(FakeConfig);

impl Fixture for Fixt {
    fn store(&self) -> &dyn ConfigStore {
        &self.0
    }
    fn put(&self, schema: &Schema, text: &str) {
        self.0.put(schema, Source::User, text);
    }
    fn remove(&self, schema: &Schema) {
        self.0.remove(schema, Source::User);
    }
    fn make_managed(&self, schema: &Schema) -> bool {
        self.0.manage(schema);
        true
    }
    fn settle(&self) {}
    fn text(&self, schema: &Schema) -> Option<String> {
        self.0.text(schema, Source::User)
    }
}

#[test]
fn the_fake_passes_the_conformance_suite() {
    conformance::conformance(|| Fixt(FakeConfig::new())).unwrap();
}

#[test]
fn the_fake_can_fail_a_write_and_say_where_a_file_is() {
    let f = FakeConfig::new();
    f.fail_writes(true);
    assert!(matches!(
        f.set(&SCHEMA, &SIZE, Value::Int(2)),
        Err(StoreError::Io(_))
    ));
    f.fail_writes(false);
    assert_eq!(f.set(&SCHEMA, &SIZE, Value::Int(2)), Ok(Written::Changed));
    let sub = f.watch(&SCHEMA);
    f.put(&SCHEMA, Source::Admin, "name = \"a\"\n");
    assert!(sub.next_within(Duration::from_millis(100)).is_some());
}

// ---- the desk's areas ---------------------------------------------------------------------

#[test]
fn every_area_is_well_formed() {
    let mut names = Vec::new();
    for schema in areas::all() {
        names.push(schema.area.name());
        let mut seen = Vec::new();
        let mut in_group = false;
        for k in schema.keys {
            assert!(!seen.contains(&k.path), "{} is listed twice", k.path);
            seen.push(k.path);
            assert!(
                !k.description.is_empty() && !k.description.contains('\n'),
                "{}",
                k.path
            );
            assert!(
                k.kind.coerce(&k.default_value()).is_ok(),
                "the default of {}.{} does not fit its kind",
                schema.area.name(),
                k.path
            );
            // Keys outside any table come first, so the generated file can be uncommented.
            let grouped = k.path.contains('.') || matches!(k.kind, Kind::Table(_));
            assert!(grouped || !in_group, "{} is after a table", k.path);
            in_group |= grouped;
        }
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 10);
    for s in areas::apps::all() {
        assert!(s.area.name().starts_with("apps/"), "{}", s.area.name());
    }
}

#[test]
fn a_file_with_every_default_uncommented_resolves_to_the_defaults_without_diagnostics() {
    for schema in areas::all() {
        let text = defaults_file(schema);
        let uncommented: String = text
            .lines()
            .filter(|l| l.starts_with("# ") && (l.contains(" = ") || l.starts_with("# [")))
            .map(|l| format!("{}\n", l.trim_start_matches("# ")))
            .collect();
        let (with, d) = resolve(schema, &user(&uncommented));
        assert!(d.is_empty(), "{}: {d:?}", schema.area.name());
        let (without, _) = resolve(schema, &[]);
        for k in schema.keys {
            // keys.toml lists the desk's chords, which live in no layer: uncommented, they are
            // the same chords said aloud.
            if schema.area == areas::keys::AREA {
                let said = with.table(&areas::keys::BINDINGS);
                let desk = areas::keys::DESK
                    .iter()
                    .map(|d| (d.id.to_owned(), Value::text(d.chord)))
                    .collect();
                assert_eq!(said, desk);
                continue;
            }
            assert_eq!(with.value(k), without.value(k), "{}", k.path);
        }
        // The commented file itself is an empty layer.
        let (_, d) = resolve(schema, &user(&text));
        assert!(d.is_empty());
    }
}

#[test]
fn the_defaults_file_for_appearance_reads_well() {
    let t = defaults_file(&areas::appearance::SCHEMA);
    assert!(t.contains("# The colour style of the desk and every app: \"light\", \"dark\", or \"auto\" to follow the sun (dark from an hour before sunset to sunrise).\n# style = \"light\"\n"), "{t}");
    assert!(t.contains("\n# [fonts]\n\n# The font of controls and menus"));
    assert!(t.contains("# interface = \"Inter 10\"\n"));
}

#[test]
fn keys_overrides_have_the_keymaps_shape() {
    use alder_command::{Chord, Command, CommandId, CommandTable, Context};
    let table = CommandTable::new(
        "shell",
        vec![
            Command::new(
                CommandId::new("shell.launcher").unwrap(),
                "Launcher",
                Context::new("app").unwrap(),
            )
            .unwrap()
            .with_chord(Chord::parse("Super+Space").unwrap()),
            Command::new(
                CommandId::new("shell.lock").unwrap(),
                "Lock",
                Context::new("app").unwrap(),
            )
            .unwrap(),
        ],
    )
    .unwrap();
    let text = "[keys]\n\"shell.launcher\" = \"Ctrl+Space\"\n\"shell.lock\" = \"none\"\n\"gone.command\" = \"Ctrl+Q\"\n";
    let (config, d) = resolve(&areas::keys::SCHEMA, &user(text));
    assert!(d.is_empty(), "{d:?}");
    let (known, unknown) = areas::keys::overrides(&config, &table);
    assert_eq!(known.len(), 2);
    assert_eq!(unknown, ["gone.command"]);
    let map = areas::keys::keymap(&config, table).unwrap();
    assert_eq!(
        map.chord_of(&CommandId::new("shell.launcher").unwrap())
            .map(ToString::to_string)
            .as_deref(),
        Some("Ctrl+Space")
    );
    assert!(
        map.chord_of(&CommandId::new("shell.lock").unwrap())
            .is_none()
    );
    // A chord that is not one is refused, for that key only.
    let (_, d) = resolve(&areas::keys::SCHEMA, &user("[keys]\n\"a.b\" = \"Hyper\"\n"));
    assert_eq!(d.len(), 1);
}

#[test]
fn the_desks_pins_default_to_what_the_shell_pins_today() {
    use areas::desk;
    let (c, _) = resolve(&desk::SCHEMA, &[]);
    assert_eq!(
        c.list(&desk::PINS),
        vec![
            Value::text("dev.alderlinux.Files"),
            Value::text("dev.alderlinux.Terminal"),
            Value::text("dev.alderlinux.Editor"),
            Value::text("dev.alderlinux.Settings"),
        ]
    );
    // A pins list the user wrote replaces the defaults whole.
    let (c, d) = resolve(
        &desk::SCHEMA,
        &user("[taskbar]\npins = [\"systemsettings\"]\n"),
    );
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(c.list(&desk::PINS), vec![Value::text("systemsettings")]);
}

#[test]
fn auto_is_a_style_that_follows_the_sun() {
    use crate::areas::appearance::*;
    let (c, d) = resolve(&SCHEMA, &user("style = \"auto\"\n"));
    assert!(d.is_empty(), "{d:?}");
    assert!(follows_sun(&c));
    // Until the sun says otherwise it is light.
    assert_eq!(style(&c), Style::Light);
    let (c, _) = resolve(&SCHEMA, &user("style = \"dark\"\n"));
    assert!(!follows_sun(&c));
}

#[test]
fn frost_is_on_by_default_and_must_be_a_boolean() {
    use crate::areas::appearance::*;
    let (c, d) = resolve(&SCHEMA, &[]);
    assert!(d.is_empty(), "{d:?}");
    assert!(frost(&c));
    let (c, d) = resolve(&SCHEMA, &user("frost = false\n"));
    assert!(d.is_empty(), "{d:?}");
    assert!(!frost(&c));
    let (c, d) = resolve(&SCHEMA, &user("frost = \"no\"\n"));
    assert!(frost(&c));
    assert_eq!(d.len(), 1);
}

#[test]
fn style_including_auto_and_frost_round_trip_through_fake_config() {
    use crate::areas::appearance::*;
    let f = FakeConfig::new();
    let read = || f.get(&SCHEMA).0;
    assert_eq!(style(&read()), Style::Light);
    assert!(!follows_sun(&read()));
    assert!(frost(&read()));
    for (text, dark, sun) in [
        ("dark", true, false),
        ("light", false, false),
        ("auto", false, true),
    ] {
        assert_eq!(
            f.set(&SCHEMA, &STYLE, Value::text(text)),
            Ok(Written::Changed)
        );
        let c = read();
        assert_eq!(c.text(&STYLE), text);
        assert_eq!(style(&c) == Style::Dark, dark, "{text}");
        assert_eq!(follows_sun(&c), sun, "{text}");
    }
    assert_eq!(
        f.set(&SCHEMA, &FROST, Value::Bool(false)),
        Ok(Written::Changed)
    );
    let c = read();
    assert!(!frost(&c));
    assert!(follows_sun(&c), "setting frost leaves the style alone");
    assert_eq!(
        f.set(&SCHEMA, &FROST, Value::Bool(false)),
        Ok(Written::Unchanged)
    );
    // Values outside the schema are refused and nothing is written.
    assert!(f.set(&SCHEMA, &STYLE, Value::text("sepia")).is_err());
    assert!(f.set(&SCHEMA, &FROST, Value::text("yes")).is_err());
    assert!(!frost(&read()) && follows_sun(&read()));
    assert_eq!(f.unset(&SCHEMA, &FROST), Ok(Written::Changed));
    assert!(frost(&read()));
}

#[test]
fn unknown_value_diagnostic_quotes_the_refused_value() {
    use crate::areas::{appearance, desk};

    // Kind::Accent
    let (_, d) = resolve(&appearance::SCHEMA, &user("accent = \"orange\"\n"));
    assert_eq!(d.len(), 1);
    assert!(
        matches!(
            &d[0].reason,
            Reason::UnknownValue { found, allowed }
                if found == "orange" && allowed.contains(&"copper".to_owned())
        ),
        "{:?}",
        d[0].reason
    );
    assert!(
        d[0].message()
            .starts_with("accent: \"orange\" is not one of:"),
        "{}",
        d[0].message()
    );

    // Kind::OneOf
    let (_, d) = resolve(&appearance::SCHEMA, &user("style = \"sepia\"\n"));
    assert_eq!(d.len(), 1);
    assert_eq!(
        d[0].reason,
        Reason::UnknownValue {
            found: "sepia".to_owned(),
            allowed: vec!["light".to_owned(), "dark".to_owned(), "auto".to_owned()],
        }
    );
    assert_eq!(
        d[0].message(),
        "style: \"sepia\" is not one of: light, dark, auto"
    );

    // Kind::List(&Kind::OneOf(..))
    let (_, d) = resolve(
        &desk::SCHEMA,
        &user("[windows]\nbuttons_left = [\"menu\", \"maximise\"]\n"),
    );
    assert_eq!(d.len(), 1);
    assert!(
        matches!(
            &d[0].reason,
            Reason::UnknownValue { found, .. } if found == "maximise"
        ),
        "{:?}",
        d[0].reason
    );
    assert!(
        d[0].message()
            .starts_with("windows.buttons_left: \"maximise\" is not one of:"),
        "{}",
        d[0].message()
    );
}
