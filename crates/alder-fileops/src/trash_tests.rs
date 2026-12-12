//! The Trash page's contract (#780): the 30-day rule, the permits, whose Trash, and F14.

use std::collections::BTreeSet;

use alder_fileops_kernel::DeletePermit;
use groves_core::kernel::GroveName;
use groves_core::location::Location;
use proptest::prelude::*;

use crate::trash::{ExpiryPermit, TRASH_DAYS, TrashPlace, expired, expires};
use crate::{
    EntryKind, FileSpec, FsError, MemFs, Mtime, Path, Size, Trash, TrashId, TrashItem, Tree,
    VolumeSpec, WriteMode,
};

const DAY: u64 = 86_400_000;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn item(id: u64, deleted: u64) -> TrashItem {
    TrashItem {
        id: TrashId::new(id),
        original: p("/home/me/a"),
        kind: EntryKind::File,
        size: Size::new(1),
        deleted: Mtime::new(deleted),
        place: TrashPlace::Computer,
    }
}

#[test]
fn days_left_count_down_and_stop_at_zero() {
    let i = item(1, 1_000);
    let at = |ms: u64| expires(&i, Mtime::new(1_000 + ms));
    assert_eq!(at(0), TRASH_DAYS);
    assert_eq!(at(1), TRASH_DAYS);
    assert_eq!(at(DAY), TRASH_DAYS - 1);
    assert_eq!(at(29 * DAY), 1);
    assert_eq!(at(30 * DAY - 1), 1);
    assert_eq!(at(30 * DAY), 0);
    assert_eq!(at(400 * DAY), 0);
    // A clock that went back counts as just now.
    assert_eq!(expires(&i, Mtime::new(0)), TRASH_DAYS);
}

#[test]
fn expired_names_exactly_the_old_ones_in_order() {
    let now = Mtime::new(100 * DAY);
    let items = [
        item(1, 100 * DAY - 30 * DAY),
        item(2, 100 * DAY - 29 * DAY),
        item(3, 0),
    ];
    assert_eq!(expired(&items, now), vec![TrashId::new(1), TrashId::new(3)]);
}

#[test]
fn an_expiry_permit_exists_only_for_an_expired_item() {
    let i = item(7, 0);
    assert!(ExpiryPermit::for_item(&i, Mtime::new(30 * DAY - 1)).is_none());
    let permit = ExpiryPermit::for_item(&i, Mtime::new(30 * DAY)).unwrap();
    assert_eq!(permit.id(), TrashId::new(7));
}

fn fixture() -> MemFs {
    MemFs::build()
        .file("/home/me/notes.txt", FileSpec::text("n"))
        .file(
            "/home/me/Groves/rust/src/main.rs",
            FileSpec::text("fn main() {}"),
        )
        .file("/run/media/me/STICK/photo.jpg", FileSpec::text("p"))
        .folder("/home/me/Documents")
        .groves("/home/me/Groves")
        .volume(
            "/run/media/me/STICK",
            VolumeSpec::new("STICK", Size::new(1_000_000)),
        )
        .finish()
        .unwrap()
}

#[test]
fn an_item_says_whose_trash_it_is_in() {
    let mut fs = fixture();
    let home = fs.trash(&p("/home/me/notes.txt")).unwrap();
    let grove = fs.trash(&p("/home/me/Groves/rust/src/main.rs")).unwrap();
    let drive = fs.trash(&p("/run/media/me/STICK/photo.jpg")).unwrap();
    assert_eq!(home.place, TrashPlace::Computer);
    assert_eq!(
        grove.place,
        TrashPlace::Grove(GroveName::parse("rust").unwrap())
    );
    assert!(matches!(&drive.place, TrashPlace::Drive(n) if n.as_str() == "STICK"));
    let listed = fs.items().unwrap();
    assert_eq!(
        listed.iter().map(|i| i.place.clone()).collect::<Vec<_>>(),
        vec![home.place, grove.place, drive.place]
    );
}

#[test]
fn the_place_follows_the_browser_models_location() {
    let name = GroveName::parse("rust").unwrap();
    assert_eq!(
        TrashPlace::of(&Location::Grove {
            name: name.clone(),
            path: "src".into()
        }),
        Some(TrashPlace::Grove(name))
    );
    assert_eq!(
        TrashPlace::of(&Location::Home { path: "a".into() }),
        Some(TrashPlace::Computer)
    );
    assert!(TrashPlace::of(&Location::System).is_none());
}

#[test]
fn restore_asks_where_when_the_folder_is_gone() {
    let mut fs = MemFs::build()
        .file("/x/y.txt", FileSpec::text("y"))
        .finish()
        .unwrap();
    let it = fs.trash(&p("/x/y.txt")).unwrap();
    fs.remove(&p("/x")).unwrap();
    assert_eq!(fs.restore(it.id), Err(FsError::NotFound(p("/x"))));
    // restore_to puts it in a folder the person picks, under its own name.
    fs.create_folder(&p("/elsewhere")).unwrap();
    assert_eq!(
        fs.restore_to(it.id, &p("/elsewhere")),
        Ok(p("/elsewhere/y.txt"))
    );
    assert_eq!(fs.count(), Ok(0));
}

#[test]
fn a_failure_part_way_through_empty_leaves_the_rest_listed() {
    let mut fs = MemFs::build()
        .file("/a", FileSpec::text("a"))
        .file("/b", FileSpec::text("b"))
        .file("/c", FileSpec::text("c"))
        .finish()
        .unwrap();
    for name in ["/a", "/b", "/c"] {
        fs.trash(&p(name)).unwrap();
    }
    let applied = fs.effects_applied();
    fs.fail_after(applied + 1, FsError::Io);
    assert_eq!(fs.empty(DeletePermit::confirmed()), Err(FsError::Io));
    assert_eq!(fs.count(), Ok(2));
    assert_eq!(fs.empty(DeletePermit::confirmed()), Ok(()));
    assert_eq!(fs.count(), Ok(0));
}

#[derive(Clone, Debug)]
enum Act {
    Trash(usize),
    Restore(usize),
    RestoreTo(usize),
    Purge(usize),
    Empty,
    PurgeExpired(usize),
    /// Everything else a person or a program can do to the tree.
    Write(usize),
    Remove(usize),
    Rename(usize, usize),
    Advance(u64),
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        (0..6usize).prop_map(Act::Trash),
        (0..6usize).prop_map(Act::Restore),
        (0..6usize).prop_map(Act::RestoreTo),
        (0..6usize).prop_map(Act::Purge),
        Just(Act::Empty),
        (0..6usize).prop_map(Act::PurgeExpired),
        (0..6usize).prop_map(Act::Write),
        (0..6usize).prop_map(Act::Remove),
        (0..6usize, 0..6usize).prop_map(|(a, b)| Act::Rename(a, b)),
        (0..40u64).prop_map(Act::Advance),
    ]
}

fn file(i: usize) -> Path {
    p(&format!("/w/f{i}"))
}

fn ids(fs: &MemFs) -> BTreeSet<TrashId> {
    fs.items().unwrap().iter().map(|i| i.id).collect()
}

proptest! {
    /// F14: an item leaves the Trash only by `restore`, `restore_to`, `purge`, `purge_expired`
    /// or `empty`, and each of those that fails leaves it listed. Nothing a person does to the
    /// tree (write, remove, rename, trash more, time passing) changes the set of items other
    /// than by adding the new one.
    #[test]
    fn f14_an_item_leaves_only_by_the_named_calls(acts in proptest::collection::vec(act(), 0..40)) {
        let mut fs = MemFs::build()
            .folder("/w")
            .folder("/dest")
            .finish()
            .unwrap();
        for i in 0..6 {
            fs.write(&file(i), b"x", WriteMode::Overwrite).unwrap();
        }
        let permit = DeletePermit::confirmed();
        let mut listed = ids(&fs);
        let mut ordered: Vec<TrashId> = Vec::new();
        for a in acts {
            let before = listed.clone();
            let pick = |n: usize| ordered.get(n % ordered.len().max(1)).copied();
            match a {
                Act::Trash(i) => {
                    if let Ok(item) = fs.trash(&file(i)) {
                        prop_assert!(!before.contains(&item.id));
                        ordered.push(item.id);
                    }
                    let now = ids(&fs);
                    prop_assert!(before.is_subset(&now), "trashing removed an item");
                }
                Act::Restore(n) | Act::RestoreTo(n) | Act::Purge(n) | Act::PurgeExpired(n) => {
                    let Some(id) = pick(n) else { continue };
                    let known = before.contains(&id);
                    let result = match a {
                        Act::Restore(_) => fs.restore(id).map(|_| ()),
                        Act::RestoreTo(_) => fs.restore_to(id, &p("/dest")).map(|_| ()),
                        Act::Purge(_) => fs.purge(id, permit),
                        _ => {
                            let item = fs.items().unwrap().into_iter().find(|i| i.id == id);
                            match item.and_then(|i| ExpiryPermit::for_item(&i, fs.clock())) {
                                Some(permit) => fs.purge_expired(permit),
                                None => continue,
                            }
                        }
                    };
                    let now = ids(&fs);
                    if result.is_ok() {
                        prop_assert!(known);
                        prop_assert!(!now.contains(&id));
                        prop_assert_eq!(now.len() + 1, before.len());
                    } else {
                        prop_assert_eq!(&now, &before, "a failing call changed the Trash");
                    }
                }
                Act::Empty => {
                    prop_assert_eq!(fs.empty(permit), Ok(()));
                    prop_assert_eq!(fs.count(), Ok(0));
                }
                Act::Write(i) => {
                    let _ = fs.write(&file(i), b"y", WriteMode::Overwrite);
                    prop_assert_eq!(ids(&fs), before);
                }
                Act::Remove(i) => {
                    let _ = fs.remove(&file(i));
                    prop_assert_eq!(ids(&fs), before);
                }
                Act::Rename(i, j) => {
                    let _ = fs.rename(&file(i), &file(j), crate::RenameMode::NoReplace);
                    prop_assert_eq!(ids(&fs), before);
                }
                Act::Advance(days) => {
                    fs.set_clock(Mtime::new(fs.clock().millis() + days * DAY));
                    prop_assert_eq!(ids(&fs), before);
                }
            }
            listed = ids(&fs);
        }
    }

    /// F14: `expired` never names an item younger than 30 days, and names every older one;
    /// `expires` is 0 exactly for those; an expiry permit exists exactly for those.
    #[test]
    fn f14_expired_never_names_a_young_item(
        ages in proptest::collection::vec(0..(90 * DAY), 0..20),
        now in (90 * DAY)..(200 * DAY),
    ) {
        let items: Vec<TrashItem> = ages
            .iter()
            .enumerate()
            .map(|(i, age)| item(i as u64 + 1, now - age))
            .collect();
        let now = Mtime::new(now);
        let named = expired(&items, now);
        for i in &items {
            let age = now.millis() - i.deleted.millis();
            let old = age >= TRASH_DAYS * DAY;
            prop_assert_eq!(named.contains(&i.id), old);
            prop_assert_eq!(expires(i, now) == 0, old);
            prop_assert_eq!(ExpiryPermit::for_item(i, now).is_some(), old);
            if !old {
                prop_assert!(expires(i, now) >= 1 && expires(i, now) <= TRASH_DAYS);
            }
        }
    }
}
