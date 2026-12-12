use alder_domain::AppId;

use crate::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn app(id: &str) -> AppId {
    AppId::new(id)
}

fn policy() -> RecentsPolicy {
    RecentsPolicy::keep_last(100)
}

#[test]
fn a_list_built_from_a_literal_is_newest_first_and_knows_what_is_there() {
    let fs = MemRecents::new()
        .with(
            &p("/home/a.txt"),
            &app("dev.alderlinux.Editor"),
            Mtime::new(10),
        )
        .with_missing(
            &p("/home/gone.txt"),
            &app("dev.alderlinux.Editor"),
            Mtime::new(30),
        )
        .with_missing(
            &p("/home/b.txt"),
            &app("dev.alderlinux.Files"),
            Mtime::new(20),
        );
    let list = fs.list(10).unwrap();
    let names: Vec<_> = list
        .iter()
        .map(|r| (r.path.to_string(), r.present))
        .collect();
    assert_eq!(
        names,
        [
            ("/home/gone.txt".to_owned(), false),
            ("/home/b.txt".to_owned(), false),
            ("/home/a.txt".to_owned(), true)
        ]
    );
    assert_eq!(fs.list(1).unwrap().len(), 1);
    assert_eq!(fs.list(0).unwrap(), vec![]);
}

#[test]
fn noting_a_file_twice_keeps_one_entry_with_the_later_time() {
    let mut fs = MemRecents::new();
    let f = p("/home/a.txt");
    fs.note_opened(&f, &app("dev.alderlinux.Files"), Mtime::new(50), &policy())
        .unwrap();
    fs.note_opened(&f, &app("dev.alderlinux.Editor"), Mtime::new(90), &policy())
        .unwrap();
    // An older note (a clock that went back) does not move the time back.
    fs.note_opened(&f, &app("dev.alderlinux.Files"), Mtime::new(70), &policy())
        .unwrap();
    let list = fs.list(10).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].opened, Mtime::new(90));
    assert_eq!(
        list[0].app,
        app("dev.alderlinux.Files"),
        "the latest opener"
    );
}

#[test]
fn a_forgotten_entry_stays_gone_until_opened_again() {
    let mut fs = MemRecents::new();
    let (a, b) = (p("/a"), p("/b"));
    fs.note_opened(&a, &app("x"), Mtime::new(1), &policy())
        .unwrap();
    fs.note_opened(&b, &app("x"), Mtime::new(2), &policy())
        .unwrap();
    fs.forget(&a).unwrap();
    fs.forget(&p("/never")).unwrap();
    assert_eq!(fs.list(10).unwrap().len(), 1);
    fs.note_opened(&a, &app("x"), Mtime::new(3), &policy())
        .unwrap();
    assert_eq!(fs.list(10).unwrap()[0].path, a);
    fs.clear().unwrap();
    assert_eq!(fs.list(10).unwrap(), vec![]);
}

#[test]
fn the_policy_is_the_callers() {
    let mut fs = MemRecents::new();
    let private = RecentsPolicy {
        never_under: vec![p("/groves/secret")],
        keep: 2,
        max_age: Some(100),
    };
    assert_eq!(
        fs.note_opened(
            &p("/groves/secret/home/x"),
            &app("x"),
            Mtime::new(1),
            &private
        ),
        Ok(Noted::Skipped)
    );
    assert_eq!(fs.list(10).unwrap(), vec![]);
    for (name, t) in [("a", 10), ("b", 20), ("c", 30)] {
        fs.note_opened(&p(&format!("/{name}")), &app("x"), Mtime::new(t), &private)
            .unwrap();
    }
    let kept: Vec<_> = fs
        .list(10)
        .unwrap()
        .iter()
        .map(|r| r.path.to_string())
        .collect();
    assert_eq!(kept, ["/c", "/b"], "only two are kept");
    fs.note_opened(&p("/d"), &app("x"), Mtime::new(125), &private)
        .unwrap();
    let kept: Vec<_> = fs
        .list(10)
        .unwrap()
        .iter()
        .map(|r| r.path.to_string())
        .collect();
    assert_eq!(kept, ["/d", "/c"], "older than the age limit goes");
}

#[test]
fn the_fake_records_calls_and_announces_changes() {
    let mut fs = MemRecents::new();
    let events = fs.subscribe().unwrap();
    let a = p("/a");
    fs.note_opened(&a, &app("x"), Mtime::new(1), &policy())
        .unwrap();
    fs.note_opened(
        &p("/s/y"),
        &app("x"),
        Mtime::new(1),
        &RecentsPolicy {
            never_under: vec![p("/s")],
            ..policy()
        },
    )
    .unwrap();
    fs.forget(&a).unwrap();
    fs.clear().unwrap();
    assert_eq!(
        fs.calls(),
        [
            RecentsCall::Noted {
                path: a.clone(),
                app: app("x"),
                now: Mtime::new(1)
            },
            RecentsCall::Skipped(p("/s/y")),
            RecentsCall::Forgotten(a.clone()),
            RecentsCall::Cleared
        ]
    );
    assert_eq!(
        events.drain(),
        [
            RecentsChange::Noted(a.clone()),
            RecentsChange::Forgotten(a),
            RecentsChange::Cleared
        ]
    );
}

#[test]
fn an_unreachable_list_is_a_typed_error() {
    let mut fs = MemRecents::new();
    fs.set_unavailable(true);
    assert_eq!(fs.list(1), Err(RecentsError::Unavailable));
    assert_eq!(fs.clear(), Err(RecentsError::Unavailable));
    fs.set_unavailable(false);
    assert_eq!(fs.list(1), Ok(vec![]));
}
