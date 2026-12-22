use super::*;
use proptest::prelude::*;

fn path(text: &str) -> Path {
    Path::parse(text).unwrap()
}

#[test]
fn a_drive_is_named_from_where_it_was_mounted() {
    let on = |p: &str| drive_name(&path(p));
    assert_eq!(
        on("/run/media/example/Rowan\u{2019}s stick/Trips/a.md").as_deref(),
        Some("Rowan\u{2019}s stick")
    );
    assert_eq!(on("/media/example/STICK/a.md").as_deref(), Some("STICK"));
    assert_eq!(on("/run/media/example/a.md"), None);
    assert_eq!(on("/home/example/media/a/b.md"), None);
}

#[test]
fn the_banner_says_why_and_never_claims_safety_it_does_not_have() {
    let why = Why::DriveRemoved("Stick".into());
    let text = |b: Banner| b.detail.unwrap().as_str().to_owned();
    let safe = banner("a.md", &why, 12, true, true).unwrap();
    assert_eq!(safe.title.as_str(), "Couldn\u{2019}t save a.md");
    assert_eq!(safe.tone, Tone::Danger);
    assert_eq!(
        safe.actions
            .iter()
            .map(|a| a.id.as_str())
            .collect::<Vec<_>>(),
        [SAVE_AS, SAVE_COPY]
    );
    assert_eq!(
        text(safe),
        "The drive \u{201c}Stick\u{201d} was removed. Your 12 unsaved lines are kept safe in Editor and nothing is lost; Editor tries again when the drive is back."
    );
    let lost = text(banner("a.md", &why, 12, false, false).unwrap());
    assert!(!lost.contains("safe in Editor") && !lost.contains("nothing is lost"));
    assert!(!lost.contains("tries again"));
}

#[test]
fn copies_are_numbered_before_the_suffix() {
    assert_eq!(copy_name("a.md", 1), "a.md");
    assert_eq!(copy_name("a.md", 2), "a 2.md");
    assert_eq!(copy_name(".bashrc", 2), ".bashrc 2");
    assert_eq!(copy_name("Makefile", 3), "Makefile 3");
}

fn lines() -> impl Strategy<Value = Vec<String>> {
    proptest::collection::vec("[ab]{0,2}", 0..12)
}

proptest! {
    #[test]
    fn unsaved_lines_are_bounded_and_nothing_saved_counts(a in lines(), b in lines()) {
        let (a, b) = (a.join("\n"), b.join("\n"));
        prop_assert_eq!(unsaved_lines(&a, &a), 0);
        prop_assert!(unsaved_lines(&a, &b) <= b.lines().count());
        prop_assert!(unsaved_lines(&a, &b) >= b.lines().count().saturating_sub(a.lines().count()));
        prop_assert_eq!(unsaved_lines("", &b), b.lines().count());
    }

    #[test]
    fn every_copy_name_is_new_and_a_name(n in 2u32..1000, stem in "[a-z]{1,8}", ext in "[a-z]{1,3}") {
        let name = format!("{stem}.{ext}");
        let one = copy_name(&name, n);
        prop_assert!(one != name && one != copy_name(&name, n + 1));
        prop_assert!(alder_fileops::Name::new(&one).is_ok());
    }
}
