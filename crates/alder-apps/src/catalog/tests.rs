use super::*;
use alder_domain::AppId;
use proptest::prelude::*;

const EDITOR: &str = "\
[Desktop Entry]
Type=Application
Name=Text Editor
Name[de]=Texteditor
GenericName=Text editor
Comment=Edit text
Keywords=notes;code;a\\;b;
Icon=org.example.Editor
Categories=Utility;TextEditor;
MimeType=text/plain;text/markdown;not a type;TEXT/X-Rust;
Actions=new-window;missing;
X-Flatpak=org.example.Editor

[Desktop Action new-window]
Name=New Window
Exec=editor --new-window

[Desktop Action other]
Name=Other
";

#[test]
fn reads_an_entry() {
    let e = parse_entry("org.example.Editor.desktop", EDITOR);
    let Some(e) = e else { panic!("a valid entry") };
    assert_eq!(e.id, AppId::new("org.example.Editor"));
    assert_eq!(e.name, "Text Editor");
    assert_eq!(e.generic_name.as_deref(), Some("Text editor"));
    assert_eq!(e.keywords, ["notes", "code", "a;b"]);
    assert_eq!(
        e.icon.as_ref().map(IconName::as_str),
        Some("org.example.Editor")
    );
    assert_eq!(e.categories, ["Utility", "TextEditor"]);
    let types: Vec<&str> = e.mime_types.iter().map(MimeType::as_str).collect();
    assert_eq!(types, ["text/plain", "text/markdown", "text/x-rust"]);
    assert_eq!(e.actions.len(), 1, "an action without a group is dropped");
    assert_eq!(
        e.actions.first().map(|a| a.name.as_str()),
        Some("New Window")
    );
    assert!(e.shown);
    assert_eq!(e.origin, Origin::Flatpak);
}

#[test]
fn a_groves_app_is_marked() {
    let text = "[Desktop Entry]\nType=Application\nName=Code\nX-Groves-Grove=dev\n";
    let e = parse_entry("code", text);
    assert_eq!(
        e.map(|e| e.origin),
        GroveName::parse("dev").map(Origin::Grove)
    );
    // A grove name that is not one: the app is left out, never passed off as a host app.
    let bad = "[Desktop Entry]\nType=Application\nName=Code\nX-Groves-Grove=../x\n";
    assert_eq!(parse_entry("code", bad), None);
}

#[test]
fn what_is_not_an_app() {
    assert_eq!(parse_entry("a", ""), None);
    assert_eq!(
        parse_entry("a", "[Desktop Entry]\nType=Link\nName=x\n"),
        None
    );
    assert_eq!(
        parse_entry("a", "[Desktop Entry]\nType=Application\n"),
        None
    );
    assert_eq!(parse_entry("a", "Type=Application\nName=x\n"), None);
    assert_eq!(
        parse_entry("", "[Desktop Entry]\nType=Application\nName=x\n"),
        None
    );
    let hidden = "[Desktop Entry]\nType=Application\nName=x\nNoDisplay=true\n";
    assert_eq!(parse_entry("a", hidden).map(|e| e.shown), Some(false));
    let escaped = "[Desktop Entry]\nType=Application\nName=a\\sb\\\\c\n";
    assert_eq!(
        parse_entry("a", escaped).map(|e| e.name),
        Some("a b\\c".to_owned())
    );
}

#[test]
fn mime_grammar() {
    for ok in [
        "text/plain",
        "x-scheme-handler/https",
        "application/vnd.a+b-c",
        "Text/Plain",
    ] {
        assert!(MimeType::parse(ok).is_ok(), "{ok}");
    }
    assert_eq!(
        MimeType::parse("Text/Plain").map(|m| m.to_string()),
        Ok("text/plain".into())
    );
    assert_eq!(MimeType::parse("text"), Err(MimeError::NoSlash));
    assert_eq!(MimeType::parse("a/b/c"), Err(MimeError::NoSlash));
    assert_eq!(MimeType::parse("/b"), Err(MimeError::BadLength));
    assert_eq!(MimeType::parse("a/"), Err(MimeError::BadLength));
    assert_eq!(MimeType::parse("text/*"), Err(MimeError::BadCharacter));
    assert_eq!(
        MimeType::parse("text/plain; charset=utf-8"),
        Err(MimeError::BadCharacter)
    );
    assert_eq!(MimeType::parse(" text/plain"), Err(MimeError::BadCharacter));
    assert_eq!(MimeType::parse("-a/b"), Err(MimeError::BadCharacter));
    let long = format!("a/{}", "b".repeat(128));
    assert_eq!(MimeType::parse(&long), Err(MimeError::BadLength));
    assert_eq!(
        MimeType::parse("image/png").map(|m| m.kind().to_owned()),
        Ok("image".into())
    );
}

#[test]
fn grove_names() {
    for ok in ["dev", "a", "work-2", "a.b_c"] {
        assert!(GroveName::parse(ok).is_some(), "{ok}");
    }
    for bad in ["", "-a", "a b", "a/b", &"x".repeat(64)] {
        assert!(GroveName::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn the_fake_passes_the_conformance_suite() {
    assert_eq!(conformance::run(&|f| FakeApps::new(f)), Ok(()));
}

#[test]
fn the_fake_records_fails_and_announces() {
    let fake = FakeApps::new(&conformance::fixture());
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = std::rc::Rc::clone(&seen);
    let _sub = fake.watch(Box::new(move |c| sink.borrow_mut().push(c.clone())));

    let editor = AppId::new("org.example.Editor");
    assert_eq!(fake.set_startup(&editor, true), Ok(()));
    assert_eq!(fake.requests(), [Request::SetStartup(editor.clone(), true)]);

    fake.fail_with(AppsError::Unavailable("gone".into()));
    assert!(fake.list().is_err());
    assert!(fake.set_startup(&editor, false).is_err());
    assert_eq!(fake.requests().len(), 1, "a failed call is not recorded");
    fake.heal();
    assert!(fake.list().is_ok());

    let new = AppEntry::new(AppId::new("org.example.New"), "New");
    fake.install(new.clone());
    fake.install(AppEntry::new(AppId::new("org.example.New"), "Newer"));
    fake.uninstall(&new.id);
    let changes = seen.borrow().clone();
    assert_eq!(
        changes,
        [
            Change::StartupChanged(editor),
            Change::Installed(new.id.clone()),
            Change::Updated(new.id.clone()),
            Change::Removed(new.id),
        ]
    );
}

proptest! {
    // The parser is total, and what it returns is consistent, for any text at all.
    #[test]
    fn parse_entry_never_panics(id in ".{0,20}", text in ".{0,400}") {
        let _ = parse_entry(&id, &text);
    }

    #[test]
    fn parse_entry_on_entry_shaped_text(
        name in "[ -~]{0,30}",
        key in "[A-Za-z\\[\\]-]{0,12}",
        value in "[ -~;\\\\]{0,40}",
        extra in prop::collection::vec("[ -~]{0,30}", 0..8),
    ) {
        let text = format!(
            "[Desktop Entry]\nType=Application\nName={name}\n{key}={value}\n{}\n[Desktop Action x]\n{}",
            extra.join("\n"),
            extra.join("\n"),
        );
        if let Some(e) = parse_entry("app", &text) {
            prop_assert!(!e.name.is_empty());
            prop_assert!(e.keywords.iter().all(|k| !k.is_empty()));
            prop_assert!(e.categories.iter().all(|k| !k.is_empty()));
        }
    }

    #[test]
    fn mime_parse_is_total_and_idempotent(text in ".{0,300}") {
        if let Ok(m) = MimeType::parse(&text) {
            prop_assert_eq!(MimeType::parse(m.as_str()), Ok(m.clone()));
            prop_assert_eq!(m.as_str(), text.to_ascii_lowercase());
        }
    }

    #[test]
    fn grove_name_parse_is_total(text in ".{0,100}") {
        if let Some(g) = GroveName::parse(&text) {
            prop_assert_eq!(g.as_str(), text);
        }
    }
}

/// A fake with one rule broken, to show the suite can fail: `handlers_for` forgets the default.
struct Mutant(FakeApps);

impl Apps for Mutant {
    fn list(&self) -> Result<Vec<AppEntry>, AppsError> {
        self.0.list()
    }
    fn handlers_for(&self, m: &MimeType) -> Result<Vec<AppEntry>, AppsError> {
        let mut v = self.0.handlers_for(m)?;
        v.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(v)
    }
    fn default_for(&self, m: &MimeType) -> Result<Option<AppEntry>, AppsError> {
        self.0.default_for(m)
    }
    fn set_default(&self, m: &MimeType, a: &AppId) -> Result<(), AppsError> {
        self.0.set_default(m, a)
    }
    fn default_terminal(&self) -> Result<Option<AppEntry>, AppsError> {
        self.0.default_terminal()
    }
    fn startup(&self) -> Result<Vec<AppEntry>, AppsError> {
        self.0.startup()
    }
    fn set_startup(&self, a: &AppId, on: bool) -> Result<(), AppsError> {
        self.0.set_startup(a, on)
    }
    fn watch(&self, f: Box<dyn Fn(&Change)>) -> Subscription {
        self.0.watch(f)
    }
}

#[test]
fn the_suite_fails_a_broken_implementation() {
    let got = conformance::run(&|f| Mutant(FakeApps::new(f)));
    assert!(got.is_err_and(|e| e.contains("the default first")));
}
