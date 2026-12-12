//! The suite every [`Apps`] implementation passes: the fake here, the GIO adapter in
//! `alder-apps-gio`.
//!
//! An implementation is offered as a factory, `make(&Fixture) -> A`, that builds it in the state
//! the fixture says (the adapter writes the fixture into a throwaway desktop-entry directory and
//! settings store). [`run`] builds a fresh one for each group of checks, so they cannot affect
//! each other, and returns the first failure as text. [`fixture`] is the state they start from.
//!
//! ```
//! use alder_apps::{FakeApps, conformance};
//! assert_eq!(conformance::run(&|f| FakeApps::new(f)), Ok(()));
//! ```

use alder_domain::AppId;
use std::cell::RefCell;
use std::rc::Rc;

use super::entry::{AppEntry, GroveName, Origin};
use super::fake::Fixture;
use super::mime::MimeType;
use super::port::{Apps, AppsError, Change};

/// The result of a check: `Err` says what was wrong.
pub type Check = Result<(), String>;

fn mimes(list: &[&str]) -> Vec<MimeType> {
    list.iter()
        .filter_map(|m| MimeType::parse(m).ok())
        .collect()
}

fn mime(s: &str) -> Result<MimeType, String> {
    MimeType::parse(s).map_err(|e| format!("fixture type {s}: {e}"))
}

fn expect(ok: bool, what: impl FnOnce() -> String) -> Check {
    if ok { Ok(()) } else { Err(what()) }
}

fn ids(entries: &[AppEntry]) -> Vec<String> {
    entries.iter().map(|e| e.id.as_str().to_owned()).collect()
}

fn same(what: &str, got: Vec<String>, want: &[&str]) -> Check {
    let want: Vec<String> = want.iter().map(|s| (*s).to_owned()).collect();
    expect(got == want, || {
        format!("{what}: got {got:?}, want {want:?}")
    })
}

fn app(name: &str, id: &str, types: &[&str]) -> AppEntry {
    AppEntry {
        mime_types: mimes(types),
        ..AppEntry::new(AppId::new(id), name)
    }
}

/// The state the checks start from: seven apps (one hidden, one Flatpak, one a grove's), an
/// explicit default for `text/plain`, a terminal and one startup app.
pub fn fixture() -> Fixture {
    let hidden = AppEntry {
        shown: false,
        ..app("Hidden Tool", "org.example.Hidden", &["image/png"])
    };
    let photos = AppEntry {
        origin: Origin::Flatpak,
        ..app("Photos", "org.example.Photos", &["image/png"])
    };
    let grove_app = AppEntry {
        origin: GroveName::parse("dev").map_or(Origin::Host, Origin::Grove),
        ..app("Grove App", "org.example.GroveApp", &[])
    };
    let terminal = AppEntry {
        categories: vec!["TerminalEmulator".to_owned()],
        ..app("Terminal", "org.example.Terminal", &[])
    };
    Fixture {
        entries: vec![
            app("Viewer", "org.example.Viewer", &["image/png", "text/plain"]),
            terminal,
            hidden,
            app("Notes", "org.example.Notes", &["text/plain"]),
            photos,
            grove_app,
            app(
                "Editor",
                "org.example.Editor",
                &["text/plain", "text/markdown"],
            ),
        ],
        defaults: mimes(&["text/plain"])
            .into_iter()
            .map(|m| (m, AppId::new("org.example.Notes")))
            .collect(),
        terminal: Some(AppId::new("org.example.Terminal")),
        startup: vec![AppId::new("org.example.Notes")],
    }
}

/// Runs every group of checks against implementations built by `make`. `Ok` if all hold.
///
/// # Errors
/// The first failed check, in words.
pub fn run<A: Apps>(make: &dyn Fn(&Fixture) -> A) -> Check {
    let f = fixture();
    listing(&make(&f))?;
    handlers(&make(&f))?;
    defaults(&make(&f))?;
    startup(&make(&f))?;
    announcements(&make(&f))
}

fn listing(a: &impl Apps) -> Check {
    let all = a.list().map_err(|e| e.to_string())?;
    same(
        "list is by name, then id, and includes hidden and grove apps",
        ids(&all),
        &[
            "org.example.Editor",
            "org.example.GroveApp",
            "org.example.Hidden",
            "org.example.Notes",
            "org.example.Photos",
            "org.example.Terminal",
            "org.example.Viewer",
        ],
    )?;
    let by = |s: &str| all.iter().find(|e| e.id.as_str() == s);
    expect(by("org.example.Hidden").is_some_and(|e| !e.shown), || {
        "a hidden app is listed with shown = false".into()
    })?;
    expect(
        by("org.example.Photos").is_some_and(|e| e.origin == Origin::Flatpak),
        || "origin Flatpak survives".into(),
    )?;
    expect(
        by("org.example.GroveApp")
            .is_some_and(|e| matches!(&e.origin, Origin::Grove(g) if g.as_str() == "dev")),
        || "origin Grove(dev) survives".into(),
    )
}

fn handlers(a: &impl Apps) -> Check {
    let text = mime("text/plain")?;
    let png = mime("image/png")?;
    let none = mime("application/x-nothing")?;
    let h = |m: &MimeType| {
        a.handlers_for(m)
            .map(|v| ids(&v))
            .map_err(|e| e.to_string())
    };
    same(
        "text/plain: the default first, then list order",
        h(&text)?,
        &[
            "org.example.Notes",
            "org.example.Editor",
            "org.example.Viewer",
        ],
    )?;
    same(
        "image/png: hidden apps are not offered",
        h(&png)?,
        &["org.example.Photos", "org.example.Viewer"],
    )?;
    same("an unknown type has no handler", h(&none)?, &[])?;
    for m in [&text, &png, &none] {
        let d = a.default_for(m).map_err(|e| e.to_string())?;
        let first = h(m)?.into_iter().next();
        expect(d.map(|e| e.id.as_str().to_owned()) == first, || {
            format!("default_for({m}) is handlers_for's first")
        })?;
    }
    Ok(())
}

fn defaults(a: &impl Apps) -> Check {
    let text = mime("text/plain")?;
    let png = mime("image/png")?;
    let term = a.default_terminal().map_err(|e| e.to_string())?;
    expect(
        term.is_some_and(|t| t.id.as_str() == "org.example.Terminal"),
        || "default_terminal is the fixture's".into(),
    )?;
    let editor = AppId::new("org.example.Editor");
    a.set_default(&text, &editor).map_err(|e| e.to_string())?;
    let now = a.default_for(&text).map_err(|e| e.to_string())?;
    expect(now.is_some_and(|e| e.id == editor), || {
        "set_default is what default_for then returns".into()
    })?;
    let before = a.handlers_for(&text).map_err(|e| e.to_string())?;
    let refused = [
        (&png, "org.example.Hidden"),
        (&png, "org.example.Terminal"),
        (&text, "org.example.Photos"),
    ];
    for (m, who) in refused {
        let got = a.set_default(m, &AppId::new(who));
        expect(matches!(got, Err(AppsError::NotAHandler { .. })), || {
            format!("set_default({m}, {who}) is NotAHandler, got {got:?}")
        })?;
    }
    let got = a.set_default(&text, &AppId::new("org.example.Missing"));
    expect(matches!(got, Err(AppsError::UnknownApp(_))), || {
        format!("an uninstalled app is UnknownApp, got {got:?}")
    })?;
    let after = a.handlers_for(&text).map_err(|e| e.to_string())?;
    expect(ids(&before) == ids(&after), || {
        "a refused set_default changes nothing".into()
    })
}

fn startup(a: &impl Apps) -> Check {
    let get = || a.startup().map(|v| ids(&v)).map_err(|e| e.to_string());
    same(
        "startup starts as the fixture says",
        get()?,
        &["org.example.Notes"],
    )?;
    let editor = AppId::new("org.example.Editor");
    a.set_startup(&editor, true).map_err(|e| e.to_string())?;
    same(
        "a startup app is added, in list order",
        get()?,
        &["org.example.Editor", "org.example.Notes"],
    )?;
    a.set_startup(&editor, true).map_err(|e| e.to_string())?;
    same(
        "adding twice is the same",
        get()?,
        &["org.example.Editor", "org.example.Notes"],
    )?;
    a.set_startup(&editor, false).map_err(|e| e.to_string())?;
    a.set_startup(&editor, false).map_err(|e| e.to_string())?;
    same("removing twice is the same", get()?, &["org.example.Notes"])?;
    let got = a.set_startup(&AppId::new("org.example.Missing"), true);
    expect(matches!(got, Err(AppsError::UnknownApp(_))), || {
        format!("startup of an uninstalled app is UnknownApp, got {got:?}")
    })
}

fn announcements(a: &impl Apps) -> Check {
    let seen: Rc<RefCell<Vec<Change>>> = Rc::default();
    let sink = Rc::clone(&seen);
    let sub = a.watch(Box::new(move |c| sink.borrow_mut().push(c.clone())));
    let text = mime("text/plain")?;
    let editor = AppId::new("org.example.Editor");
    a.set_default(&text, &editor).map_err(|e| e.to_string())?;
    a.set_default(&text, &editor).map_err(|e| e.to_string())?;
    a.set_startup(&editor, true).map_err(|e| e.to_string())?;
    a.set_startup(&editor, true).map_err(|e| e.to_string())?;
    let want = vec![
        Change::DefaultChanged(text.clone()),
        Change::StartupChanged(editor.clone()),
    ];
    let got = seen.borrow().clone();
    expect(got == want, || {
        format!("watch announces each real change once: got {got:?}, want {want:?}")
    })?;
    drop(sub);
    a.set_startup(&editor, false).map_err(|e| e.to_string())?;
    expect(seen.borrow().len() == want.len(), || {
        "nothing is announced after the subscription is dropped".into()
    })
}
