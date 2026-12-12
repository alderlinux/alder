//! What any [`ConfigStore`] must do. [`FakeConfig`](crate::FakeConfig) passes it and so does the
//! adapter over real files. Each check returns `Err(what went wrong)` instead of panicking, so
//! an adapter's test can report it however it likes.

use std::time::Duration;

use crate::config::Origin;
use crate::edit::EditError;
use crate::schema::{Area, Fallback, Key, Schema};
use crate::store::{ConfigStore, SourceInfo, StoreError, Written};
use crate::value::{Kind, Reason, Severity, Value};

/// The keys the suite uses.
pub static SIZE: Key = Key {
    path: "size",
    kind: Kind::Int { min: 1, max: 10 },
    fallback: Fallback::Int(5),
    description: "A whole number from 1 to 10.",
    earlier: &[],
};
pub static NAME: Key = Key {
    path: "name",
    kind: Kind::Text,
    fallback: Fallback::Text("x"),
    description: "Some text.",
    earlier: &["old_name"],
};
pub static FAST: Key = Key {
    path: "speed.fast",
    kind: Kind::Bool,
    fallback: Fallback::Bool(false),
    description: "A switch inside a table.",
    earlier: &[],
};
static KEYS: [Key; 3] = [SIZE, NAME, FAST];

/// The area the suite uses.
pub static SCHEMA: Schema = Schema::new(Area::new("conformance"), &KEYS);

/// A store under test, and the means to change what is on its disk.
pub trait Fixture {
    fn store(&self) -> &dyn ConfigStore;
    /// The user's file for `schema` now holds `text`, as if an editor saved it.
    fn put(&self, schema: &Schema, text: &str);
    /// The user's file for `schema` is gone.
    fn remove(&self, schema: &Schema);
    /// The user's file becomes one the store cannot write. `false` if this fixture cannot.
    fn make_managed(&self, schema: &Schema) -> bool;
    /// Waits as long as the store needs to notice what `put` and `remove` did.
    fn settle(&self);
    /// The text of the user's file now.
    fn text(&self, schema: &Schema) -> Option<String>;
}

fn ensure(ok: bool, what: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what.to_owned()) }
}

type Check<F> = fn(&F) -> Result<(), String>;

/// Runs every check on a fresh fixture each: `make` builds one.
///
/// # Errors
///
/// The first thing the store got wrong.
pub fn conformance<F: Fixture>(make: impl Fn() -> F) -> Result<(), String> {
    let checks: [(&str, Check<F>); 11] = [
        ("absent", absent),
        ("partial", partial),
        ("syntax error", syntax),
        ("one bad value", bad_value),
        ("unknown keys and earlier names", unknown_and_earlier),
        ("set creates", set_creates),
        ("set is local", set_local),
        ("set refuses", set_refuses),
        ("unset", unset_removes),
        ("managed", managed),
        ("watch", watch),
    ];
    for (name, check) in checks {
        check(&make()).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

fn absent<F: Fixture>(f: &F) -> Result<(), String> {
    let (c, d) = f.store().get(&SCHEMA);
    ensure(d.is_empty(), "no file has diagnostics")?;
    ensure(
        c.int(&SIZE) == 5 && c.text(&NAME) == "x",
        "no file is the defaults",
    )?;
    ensure(c.origin(&SIZE) == Origin::Default, "a default says so")?;
    ensure(
        f.store().source(&SCHEMA) == SourceInfo::Absent,
        "no file is Absent",
    )
}

fn partial<F: Fixture>(f: &F) -> Result<(), String> {
    f.put(&SCHEMA, "size = 3\n");
    let (c, d) = f.store().get(&SCHEMA);
    ensure(d.is_empty(), "a partial file is fine")?;
    ensure(
        c.int(&SIZE) == 3 && c.text(&NAME) == "x",
        "its keys and the defaults",
    )?;
    ensure(
        c.origin(&SIZE) == Origin::Layer(crate::Source::User),
        "the value is the user's",
    )
}

fn syntax<F: Fixture>(f: &F) -> Result<(), String> {
    f.put(&SCHEMA, "size = 3\nname = = 1\n");
    let (c, d) = f.store().get(&SCHEMA);
    ensure(
        c.int(&SIZE) == 5,
        "a file that does not parse gives nothing",
    )?;
    ensure(
        d.iter()
            .any(|d| matches!(d.reason, Reason::Syntax(_)) && d.line == 2),
        "a syntax diagnostic with the line",
    )
}

fn bad_value<F: Fixture>(f: &F) -> Result<(), String> {
    f.put(&SCHEMA, "size = 99\nname = \"y\"\n");
    let (c, d) = f.store().get(&SCHEMA);
    ensure(
        c.int(&SIZE) == 5 && c.text(&NAME) == "y",
        "only the bad key is lost",
    )?;
    ensure(
        d.iter().any(|d| {
            matches!(d.reason, Reason::OutOfRange { .. })
                && d.line == 1
                && d.key.as_deref() == Some("size")
        }),
        "an out-of-range diagnostic on line 1",
    )
}

fn unknown_and_earlier<F: Fixture>(f: &F) -> Result<(), String> {
    f.put(&SCHEMA, "sise = 3\nold_name = \"z\"\n");
    let (c, d) = f.store().get(&SCHEMA);
    ensure(c.text(&NAME) == "z", "an earlier name is read")?;
    ensure(
        d.iter().all(|d| d.severity() == Severity::Note) && d.len() == 2,
        "an unknown key and an earlier name are notes",
    )?;
    ensure(
        d.iter()
            .any(|d| matches!(&d.reason, Reason::UnknownKey { nearest: Some(n) } if n == "size")),
        "an unknown key names the nearest",
    )?;
    f.store()
        .set(&SCHEMA, &SIZE, Value::Int(4))
        .map_err(|e| format!("{e:?}"))?;
    let text = f.text(&SCHEMA).unwrap_or_default();
    ensure(text.contains("sise = 3"), "an unknown key survives a set")
}

fn set_creates<F: Fixture>(f: &F) -> Result<(), String> {
    let r = f.store().set(&SCHEMA, &SIZE, Value::Int(4));
    ensure(r == Ok(Written::Changed), "set on no file changes it")?;
    let text = f.text(&SCHEMA).unwrap_or_default();
    ensure(
        text.trim() == "size = 4",
        "the new file holds that key alone",
    )?;
    ensure(f.store().get(&SCHEMA).0.int(&SIZE) == 4, "it reads back")?;
    ensure(
        matches!(f.store().source(&SCHEMA), SourceInfo::File(_)),
        "the area has a file now",
    )?;
    let r = f.store().set(&SCHEMA, &FAST, Value::Bool(true));
    ensure(r == Ok(Written::Changed), "a key in a table is set")?;
    ensure(
        f.store().get(&SCHEMA).0.bool(&FAST),
        "a key in a table reads back",
    )
}

fn set_local<F: Fixture>(f: &F) -> Result<(), String> {
    let text = "# my settings\nname = \"a\" # kept\n\n# more\nextra = 1\n";
    f.put(&SCHEMA, text);
    let r = f.store().set(&SCHEMA, &SIZE, Value::Int(2));
    ensure(r == Ok(Written::Changed), "set changes the file")?;
    let after = f.text(&SCHEMA).unwrap_or_default();
    ensure(
        after.starts_with(text.trim_end()),
        "comments, order and unknown keys stay",
    )?;
    let again = f.store().set(&SCHEMA, &SIZE, Value::Int(2));
    ensure(
        again == Ok(Written::Unchanged),
        "the same value is Unchanged",
    )?;
    ensure(
        f.text(&SCHEMA).as_deref() == Some(after.as_str()),
        "and the file is the same",
    )
}

fn set_refuses<F: Fixture>(f: &F) -> Result<(), String> {
    f.put(&SCHEMA, "size = 3\n");
    let r = f.store().set(&SCHEMA, &SIZE, Value::Int(99));
    ensure(
        matches!(
            r,
            Err(StoreError::Edit(EditError::Rejected(
                Reason::OutOfRange { .. }
            )))
        ),
        "a value out of range is refused",
    )?;
    ensure(
        f.text(&SCHEMA).as_deref() == Some("size = 3\n"),
        "and nothing is written",
    )
}

fn unset_removes<F: Fixture>(f: &F) -> Result<(), String> {
    f.put(&SCHEMA, "size = 3\nname = \"a\"\n");
    let r = f.store().unset(&SCHEMA, &SIZE);
    ensure(r == Ok(Written::Changed), "unset removes a key")?;
    ensure(
        f.store().get(&SCHEMA).0.int(&SIZE) == 5,
        "the default shows through",
    )?;
    ensure(
        f.store().unset(&SCHEMA, &SIZE) == Ok(Written::Unchanged),
        "unset of a missing key changes nothing",
    )
}

fn managed<F: Fixture>(f: &F) -> Result<(), String> {
    f.put(&SCHEMA, "size = 3\n");
    if !f.make_managed(&SCHEMA) {
        return Ok(());
    }
    let before = f.text(&SCHEMA);
    let r = f.store().set(&SCHEMA, &SIZE, Value::Int(4));
    ensure(
        matches!(r, Err(StoreError::Managed { .. })),
        "a managed file is not written",
    )?;
    ensure(f.text(&SCHEMA) == before, "and nothing changed")?;
    ensure(
        matches!(f.store().source(&SCHEMA), SourceInfo::Managed { .. }),
        "source says managed",
    )
}

fn watch<F: Fixture>(f: &F) -> Result<(), String> {
    let wait = Duration::from_secs(5);
    let quiet = Duration::from_millis(300);
    f.put(&SCHEMA, "size = 3\n");
    f.settle();
    let sub = f.store().watch(&SCHEMA);
    f.put(&SCHEMA, "size = 4\n");
    f.settle();
    let u = sub
        .next_within(wait)
        .ok_or("a change on disk is delivered")?;
    ensure(
        u.changed == ["size"] && u.config.int(&SIZE) == 4,
        "with the changed key",
    )?;
    f.put(&SCHEMA, "size = 4\n# only a comment changed\n");
    f.settle();
    ensure(
        sub.next_within(quiet).is_none(),
        "a rewrite that changes no key is not delivered",
    )?;
    f.put(&SCHEMA, "size = = 4\n");
    f.settle();
    let u = sub.next_within(wait).ok_or("a broken file is reported")?;
    ensure(
        u.changed.is_empty() && u.config.int(&SIZE) == 4,
        "and keeps the last good value",
    )?;
    ensure(
        u.diagnostics
            .iter()
            .any(|d| matches!(d.reason, Reason::Syntax(_))),
        "with its diagnostic",
    )?;
    f.remove(&SCHEMA);
    f.settle();
    let u = sub.next_within(wait).ok_or("a deleted file is delivered")?;
    ensure(
        u.config.int(&SIZE) == 5 && u.diagnostics.is_empty(),
        "the defaults show through",
    )
}
