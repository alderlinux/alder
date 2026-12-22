use super::*;
use alder_config::{ConfigStore, FakeConfig, Layer, Source, Value, resolve};

fn read(text: &str) -> Settings {
    let (config, _) = resolve(
        &SCHEMA,
        &[Layer {
            source: Source::User,
            text,
        }],
    );
    Settings::from_config(&config)
}

#[test]
fn the_defaults_are_the_rfcs() {
    assert_eq!(read(""), Settings::default());
    assert_eq!(SCHEMA.area.name(), "apps/terminal");
}

#[test]
fn every_default_fits_its_kind() {
    for key in SCHEMA.keys {
        assert_eq!(
            key.kind.coerce(&key.default_value()),
            Ok(key.default_value()),
            "{}",
            key.path
        );
    }
}

#[test]
fn a_file_changes_the_values_it_names() {
    let s = read(
        "[text]\nsize = 16\nfont = \"Iosevka\"\n[cursor]\nshape = \"bar\"\nblink = true\n\
         [colours]\ntheme = \"dark\"\n[scrollback]\nlines = 500\n[tabs]\nwhen-stopped = \"ask\"\n\
         without-grove = \"groves\"\n[commands]\nnotify = false\nnotify-after = 3\nmarks = false\n",
    );
    assert_eq!(s.size, 16.0);
    assert_eq!(s.font, "Iosevka");
    assert_eq!(s.cursor, CursorShape::Bar);
    assert!(s.blink);
    assert_eq!(s.theme, Theme::Dark);
    assert_eq!(s.scrollback, 500);
    assert_eq!(s.when_stopped, WhenStopped::Ask);
    assert_eq!(s.without_grove, WithoutGrove::Groves);
    assert!(!s.notify && !s.marks);
    assert_eq!(s.notify_after, 3);
    assert!(s.ligatures && s.colour_by_grove);
}

#[test]
fn a_bad_value_gives_the_default_for_that_key_only() {
    let (config, diagnostics) = resolve(
        &SCHEMA,
        &[Layer {
            source: Source::User,
            text: "[text]\nsize = 500\n[cursor]\nshape = \"star\"\nblink = true\n",
        }],
    );
    let s = Settings::from_config(&config);
    assert_eq!(s.size, 13.5);
    assert_eq!(s.cursor, CursorShape::Block);
    assert!(s.blink);
    assert_eq!(diagnostics.len(), 2);
}

#[test]
fn the_theme_follows_the_desk_only_when_asked() {
    assert!(Theme::Desk.dark(true) && !Theme::Desk.dark(false));
    assert!(!Theme::Light.dark(true) && Theme::Dark.dark(false));
}

#[test]
fn a_store_writes_one_key_and_a_watcher_sees_it() {
    let store = FakeConfig::new();
    let watch = store.watch(&SCHEMA);
    store.set(&SCHEMA, &SIZE, Value::Num(15.0)).unwrap();
    let update = watch.drain().pop().unwrap();
    assert_eq!(update.changed, ["text.size"]);
    assert_eq!(Settings::from_config(&update.config).size, 15.0);
}
