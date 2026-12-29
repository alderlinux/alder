use super::trash::*;
use alder_domain::{Timestamp, UtcOffset};
use alder_fileops::{
    FileSpec, FsError, GroveName, MemFs, Mtime, Path, Size, Trash, TrashId, TrashPlace, Tree,
    VolumeSpec, expires,
};
use alder_view::ActionId;
use std::error::Error;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn p(text: &str) -> Path {
    Path::parse(text).expect("a test path")
}

fn page() -> TrashPage {
    let (_, _, page) = crate::fixtures::trash().expect("the fixture");
    page
}

fn texts(view: &TrashView) -> Vec<(String, String, String, String)> {
    view.rows
        .iter()
        .map(|r| {
            (
                r.name.as_str().to_owned(),
                r.from.as_str().to_owned(),
                r.deleted.to_string(),
                r.size.to_string(),
            )
        })
        .collect()
}

#[test]
fn the_page_lists_newest_first_with_where_when_and_how_big() -> TestResult {
    let view = page().view()?;
    let names: Vec<_> = view.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "old-notes.md",
            "draft-site",
            "photos-old.zip",
            "tokenizer-old.rs",
            "IMG_4001.HEIC",
            "scan-0412.pdf",
            "budget-2026.ods"
        ]
    );
    let rows = texts(&view);
    assert_eq!(
        rows.first(),
        Some(&(
            "old-notes.md".into(),
            "~/Documents".into(),
            "Today, 07:12".into(),
            "3 KB".into()
        ))
    );
    assert_eq!(
        rows.get(1).map(|r| (r.1.as_str(), r.3.as_str())),
        Some(("~/Projects", "212 MB"))
    );
    assert_eq!(rows.get(4).map(|r| r.2.as_str()), Some("8 Dec"));
    Ok(())
}

#[test]
fn the_band_states_count_size_and_the_rule() -> TestResult {
    let view = page().view()?;
    assert_eq!(view.band.title.as_str(), "Trash");
    assert_eq!(
        view.band.detail.as_ref().map(|d| d.as_str()),
        Some("7 items, 302 MB. Items go for good 30 days after they were deleted.")
    );
    assert_eq!(view.band.actions.len(), 1);
    assert_eq!(view.band.actions[0].text.as_str(), "Empty Trash…");
    Ok(())
}

#[test]
fn a_grove_item_has_the_groves_chip_and_a_near_item_says_so() -> TestResult {
    let view = page().view()?;
    let grove = &view.rows[3];
    assert!(matches!(grove.chip, Some(alder_view::Chip::Grove { .. })));
    assert_eq!(grove.from.as_str(), "~/scratch");
    assert_eq!(
        grove.note.as_ref().map(|n| n.as_str()),
        Some("The grove’s Trash, kept for the grove")
    );
    assert!(view.rows[0].chip.is_none());
    let near = &view.rows[6];
    assert_eq!(
        near.note.as_ref().map(|n| n.as_str()),
        Some("Goes in 5 days")
    );
    // Far from the limit says nothing.
    assert_eq!(view.rows[5].note, None);
    Ok(())
}

#[test]
fn the_days_left_are_the_ports() {
    let (_, _, page) = crate::fixtures::trash().expect("the fixture");
    let last = page.items().last().expect("an item");
    assert_eq!(expires(last, Mtime::new(page.now().millis())), 5);
}

#[test]
fn the_footer_counts_until_something_is_selected_then_says_what_restore_does() -> TestResult {
    let mut page = page();
    page.select([]);
    let none = page.view()?;
    assert_eq!(none.foot.lead.as_str(), "7 items");
    assert_eq!(none.foot.size.as_str(), "302 MB");
    assert_eq!(none.foot.sentence, None);
    assert!(!none.has_selection);

    page.select([TrashId::new(2)]);
    let one = page.view()?;
    assert_eq!(one.foot.lead.as_str(), "1 selected");
    assert_eq!(
        one.foot.sentence.as_ref().map(|s| s.as_str()),
        Some("“draft-site” returns to ~/Projects; its folder is still there")
    );

    page.select([TrashId::new(2), TrashId::new(3)]);
    let two = page.view()?;
    assert_eq!(two.foot.lead.as_str(), "2 selected");
    assert_eq!(two.foot.size.as_str(), "298 MB");
    assert_eq!(
        two.foot.sentence.as_ref().map(|s| s.as_str()),
        Some("“draft-site” returns to ~/Projects; its folder is still there")
    );
    assert!(two.rows[1].selected && two.rows[2].selected && !two.rows[0].selected);
    Ok(())
}

#[test]
fn a_missing_folder_is_said_before_restore_asks_where() -> TestResult {
    let (_, _, page) = crate::fixtures::trash()?;
    let mut page = TrashPage::new(
        page.items().to_vec(),
        [TrashId::new(2), TrashId::new(3)].into(),
        Setting {
            home: Some(p("/home/test")),
            groves: Vec::new(),
            now: page.now(),
            offset: UtcOffset::UTC,
        },
    );
    page.select([TrashId::new(2)]);
    assert_eq!(
        page.view()?.foot.sentence.as_ref().map(|s| s.as_str()),
        Some("“draft-site”’s folder, ~/Projects, is gone; you will choose where it goes")
    );
    page.select([TrashId::new(2), TrashId::new(3), TrashId::new(1)]);
    assert_eq!(
        page.view()?.foot.sentence.as_ref().map(|s| s.as_str()),
        Some("2 of these have no folder to return to; you will choose where they go")
    );
    Ok(())
}

#[test]
fn an_empty_trash_says_so_and_offers_nothing_to_empty() -> TestResult {
    let (_, _, full) = crate::fixtures::trash()?;
    let empty = TrashPage::new(
        Vec::new(),
        Default::default(),
        Setting {
            home: None,
            groves: Vec::new(),
            now: full.now(),
            offset: UtcOffset::UTC,
        },
    );
    let view = empty.view()?;
    assert_eq!(
        view.band.detail.as_ref().map(|d| d.as_str()),
        Some("The Trash is empty.")
    );
    assert!(!view.band.actions[0].enabled);
    assert!(empty.ask_empty().is_none());
    assert!(empty.ask_purge().is_none());
    Ok(())
}

fn world() -> MemFs {
    MemFs::build()
        .groves("/home/test/Groves")
        .folder("/home/test/Documents")
        .folder("/home/test/Groves/rust/scratch")
        .file("/home/test/Documents/a.txt", FileSpec::text("alpha"))
        .file("/home/test/Documents/b.txt", FileSpec::text("beta"))
        .file(
            "/home/test/Groves/rust/scratch/g.rs",
            FileSpec::text("fn main() {}"),
        )
        .finish()
        .expect("a test world")
}

fn setting(fs: &MemFs) -> Setting {
    Setting {
        home: Some(p("/home/test")),
        groves: Vec::new(),
        now: Timestamp::from_millis(fs.clock().millis()),
        offset: UtcOffset::UTC,
    }
}

#[test]
fn load_reads_the_port_and_finds_folders_that_are_gone() -> TestResult {
    let mut fs = world();
    fs.trash(&p("/home/test/Documents/a.txt"))?;
    fs.trash(&p("/home/test/Documents/b.txt"))?;
    fs.remove(&p("/home/test/Documents"))?;
    fs.trash(&p("/home/test/Groves/rust/scratch/g.rs"))?;
    let mut page = TrashPage::load(&fs, setting(&fs))?;
    assert_eq!(page.len(), 3);
    let grove = page
        .items()
        .iter()
        .find(|i| i.place == TrashPlace::Grove(GroveName::parse("rust").expect("a name")))
        .map(|i| i.id);
    assert!(
        grove.is_some(),
        "the grove's item says whose Trash it is in"
    );
    page.select(page.items().iter().map(|i| i.id).collect::<Vec<_>>());
    let sentence = page.view()?.foot.sentence;
    assert_eq!(
        sentence.as_ref().map(|s| s.as_str()),
        Some("2 of these have no folder to return to; you will choose where they go")
    );
    Ok(())
}

#[test]
fn restore_puts_back_what_can_go_and_asks_for_the_rest() -> TestResult {
    let mut fs = world();
    let a = fs.trash(&p("/home/test/Documents/a.txt"))?;
    let b = fs.trash(&p("/home/test/Documents/b.txt"))?;
    fs.remove(&p("/home/test/Documents/b.txt")).ok();
    let page = TrashPage::load(&fs, setting(&fs))?;
    let report = page.restore(&mut fs, &[a.id]);
    assert_eq!(
        report.restored,
        [("a.txt".to_owned(), "~/Documents/a.txt".to_owned())]
    );
    assert_eq!(
        report.toast(),
        Some((
            "Restored “a.txt” to ~/Documents/a.txt".to_owned(),
            alder_view::Tone::Neutral
        ))
    );
    assert!(fs.stat(&p("/home/test/Documents/a.txt")).is_ok());
    assert_eq!(fs.count()?, 1);

    // Its folder goes away: Restore asks, and the item stays until it is answered.
    fs.remove(&p("/home/test/Documents/a.txt"))?;
    fs.remove(&p("/home/test/Documents"))?;
    let page = TrashPage::load(&fs, setting(&fs))?;
    let report = page.restore(&mut fs, &[b.id]);
    assert_eq!(report.ask, [(b.id, "b.txt".to_owned())]);
    assert!(report.restored.is_empty() && report.toast().is_none());
    assert_eq!(fs.count()?, 1);
    fs.create_folder(&p("/home/test/Documents"))?;
    fs.create_folder(&p("/home/test/Elsewhere"))?;
    let at = page.restore_into(&mut fs, b.id, &p("/home/test/Elsewhere"))?;
    assert_eq!(at, "~/Elsewhere/b.txt");
    assert_eq!(fs.count()?, 0);
    Ok(())
}

#[test]
fn a_taken_name_is_a_refusal_in_words_and_the_item_stays() -> TestResult {
    let mut fs = world();
    let a = fs.trash(&p("/home/test/Documents/a.txt"))?;
    fs.write(
        &p("/home/test/Documents/a.txt"),
        b"new",
        alder_fileops::WriteMode::CreateNew,
    )?;
    let page = TrashPage::load(&fs, setting(&fs))?;
    let report = page.restore(&mut fs, &[a.id]);
    assert_eq!(
        report.toast(),
        Some((
            "Could not restore “a.txt”: something with that name is already there.".to_owned(),
            alder_view::Tone::Danger
        ))
    );
    assert_eq!(fs.count()?, 1);
    Ok(())
}

#[test]
fn nothing_is_purged_until_the_dialogs_confirm_button_is_pressed() -> TestResult {
    let mut fs = world();
    fs.trash(&p("/home/test/Documents/a.txt"))?;
    fs.trash(&p("/home/test/Documents/b.txt"))?;
    let mut page = TrashPage::load(&fs, setting(&fs))?;
    assert!(
        page.ask_purge().is_none(),
        "nothing selected, nothing to ask"
    );
    let ids: Vec<_> = page.items().iter().map(|i| i.id).collect();
    let a = page
        .items()
        .iter()
        .find(|i| i.original.name().is_some_and(|n| n.as_str() == "a.txt"))
        .map(|i| i.id)
        .expect("a.txt");
    assert!(ids.contains(&a));
    page.select([a]);
    let ask = page.ask_purge().expect("a question");
    let view = ask.view()?;
    assert_eq!(view.title().as_str(), "Delete “a.txt” permanently?");
    assert!(view.body().as_str().contains("cannot be undone"));
    // Cancel, or any other button, makes no permit.
    assert!(ask.clone().answer(&ActionId::new(ACTION_KEEP)?).is_none());
    assert!(ask.clone().answer(&ActionId::new(RESTORE)?).is_none());
    assert_eq!(fs.count()?, 2);
    let purged = ask
        .answer(&ActionId::new(ACTION_PURGE)?)
        .expect("a delete")
        .run(&mut fs);
    assert_eq!(
        purged,
        Purged {
            asked: 1,
            failure: None
        }
    );
    assert_eq!(purged.toast().0, "Deleted 1 item permanently");
    assert_eq!(fs.count()?, 1);
    Ok(())
}

#[test]
fn empty_trash_asks_with_the_count_and_removes_everything() -> TestResult {
    let mut fs = world();
    fs.trash(&p("/home/test/Documents/a.txt"))?;
    fs.trash(&p("/home/test/Documents/b.txt"))?;
    let page = TrashPage::load(&fs, setting(&fs))?;
    let ask = page.ask_empty().expect("a question");
    let view = ask.view()?;
    assert_eq!(view.title().as_str(), "Empty the Trash?");
    assert!(
        view.body()
            .as_str()
            .starts_with("2 items (9 B) will be deleted for good.")
    );
    assert!(view.body().as_str().ends_with("This cannot be undone."));
    assert!(ask.clone().answer(&ActionId::new(ACTION_KEEP)?).is_none());
    assert_eq!(fs.count()?, 2);
    ask.answer(&ActionId::new(ACTION_EMPTY)?)
        .expect("a delete")
        .run(&mut fs);
    assert_eq!(fs.count()?, 0);
    Ok(())
}

#[test]
fn a_failed_purge_says_so_and_what_is_left_stays_listed() -> TestResult {
    let mut fs = world();
    fs.trash(&p("/home/test/Documents/a.txt"))?;
    fs.trash(&p("/home/test/Documents/b.txt"))?;
    let mut page = TrashPage::load(&fs, setting(&fs))?;
    page.select(page.items().iter().map(|i| i.id).collect::<Vec<_>>());
    fs.fail_after(fs.effects_applied() + 1, FsError::Io);
    let purged = page
        .ask_purge()
        .and_then(|a| a.answer(&ActionId::new(ACTION_PURGE).ok()?))
        .expect("a delete")
        .run(&mut fs);
    assert_eq!(purged.failure, Some(FsError::Io));
    assert!(purged.toast().0.contains("still in the Trash"));
    assert_eq!(fs.count()?, 1);
    Ok(())
}

#[test]
fn only_what_is_thirty_days_old_is_cleared() -> TestResult {
    let day = 86_400_000;
    let mut fs = MemFs::build()
        .volume("/", VolumeSpec::new("Laptop", Size::new(1_000_000)))
        .folder("/d")
        .file("/d/old", FileSpec::text("o"))
        .file("/d/edge", FileSpec::text("e"))
        .file("/d/young", FileSpec::text("y"))
        .clock(Mtime::new(1_000 * day))
        .finish()?;
    let now = Mtime::new(1_000 * day);
    fs.set_clock(Mtime::new(now.millis() - 31 * day));
    fs.trash(&p("/d/old"))?;
    fs.set_clock(Mtime::new(now.millis() - 30 * day - 1));
    fs.trash(&p("/d/edge"))?;
    fs.set_clock(Mtime::new(now.millis() - 29 * day - 1));
    fs.trash(&p("/d/young"))?;
    let (removed, failure) = clear_expired(&mut fs, Timestamp::from_millis(now.millis()));
    assert_eq!((removed, failure), (2, None));
    let left: Vec<_> = fs.items()?.iter().map(|i| i.original.to_string()).collect();
    assert_eq!(left, ["/d/young"]);
    // Again, and nothing more goes.
    assert_eq!(
        clear_expired(&mut fs, Timestamp::from_millis(now.millis())),
        (0, None)
    );
    Ok(())
}

#[test]
fn the_frame_while_the_trash_shows_names_it_in_the_path_and_selects_its_row() -> TestResult {
    let (state, _, _) = crate::fixtures::trash()?;
    let view = match crate::view(&state)? {
        crate::WindowView::Browser(view) => view,
        crate::WindowView::Empty(_) => return Err("no browser".into()),
    };
    let controls = crate::controls::Controls::new(&state, &view)?.showing_trash()?;
    assert_eq!(controls.foot.selected().map(|r| r.as_str()), Some("trash"));
    assert_eq!(controls.places.selected(), None);
    assert!(matches!(
        &controls.header.form,
        alder_view::HeaderForm::Path(crumbs) if matches!(crumbs.as_slice(), [c] if c.text.as_str() == "Trash")
    ));
    assert!(crate::controls::Controls::is_trash(
        &alder_view::RowId::new("trash")?
    ));
    assert!(!crate::controls::Controls::is_trash(
        &alder_view::RowId::new("home")?
    ));
    // The sidebar's count is what the page lists.
    assert_eq!(state.places.trash_count, Some(7));
    Ok(())
}

#[test]
fn restore_records_undo_toast_and_undo_moves_items_back_to_trash() -> TestResult {
    let mut fs = world();
    let a = fs.trash(&p("/home/test/Documents/a.txt"))?;
    let b = fs.trash(&p("/home/test/Documents/b.txt"))?;
    let page = TrashPage::load(&fs, setting(&fs))?;
    let report = page.restore(&mut fs, &[a.id]);
    assert_eq!(report.recorded.len(), 1);
    assert!(fs.stat(&p("/home/test/Documents/a.txt")).is_ok());
    assert_eq!(fs.count()?, 1);

    let mut jobs = crate::jobs::Jobs::new();
    let custom = report.toast().map(|(words, _)| words);
    let toast = jobs
        .record_restore(&report.recorded, custom, Timestamp::from_millis(1_000))?
        .ok_or("a toast")?;
    assert_eq!(toast.text.as_str(), "Restored “a.txt” to ~/Documents/a.txt");
    assert_eq!(
        toast.undo.as_ref().map(|a| a.id.as_str()),
        Some(alder_fileops::journal::ACTION_UNDO)
    );
    assert_eq!(jobs.undo(&mut fs).map_err(|e| e.to_string())?, 1);
    assert!(fs.stat(&p("/home/test/Documents/a.txt")).is_err());
    assert_eq!(fs.count()?, 2);

    // Restoring both items at once is one Undo that moves both back to Trash.
    let page = TrashPage::load(&fs, setting(&fs))?;
    let ids: Vec<TrashId> = page.items().iter().map(|i| i.id).collect();
    let report = page.restore(&mut fs, &ids);
    assert_eq!(report.recorded.len(), 2);
    assert_eq!(fs.count()?, 0);
    let custom = report.toast().map(|(words, _)| words);
    let toast = jobs
        .record_restore(&report.recorded, custom, Timestamp::from_millis(2_000))?
        .ok_or("a toast")?;
    assert_eq!(toast.text.as_str(), "Restored 2 items");
    assert_eq!(
        toast.undo.as_ref().map(|a| a.id.as_str()),
        Some(alder_fileops::journal::ACTION_UNDO)
    );
    assert_eq!(jobs.undo(&mut fs).map_err(|e| e.to_string())?, 2);
    assert!(fs.stat(&p("/home/test/Documents/a.txt")).is_err());
    assert!(fs.stat(&p("/home/test/Documents/b.txt")).is_err());
    assert_eq!(fs.count()?, 2);
    let _ = b;
    Ok(())
}

#[test]
fn restore_undo_refuses_when_restored_item_changed() -> TestResult {
    let mut fs = world();
    let a = fs.trash(&p("/home/test/Documents/a.txt"))?;
    let page = TrashPage::load(&fs, setting(&fs))?;
    let report = page.restore(&mut fs, &[a.id]);
    let mut jobs = crate::jobs::Jobs::new();
    jobs.record_restore(&report.recorded, None, Timestamp::from_millis(1_000))?;

    fs.write(
        &p("/home/test/Documents/a.txt"),
        b"edited after restore",
        alder_fileops::WriteMode::Overwrite,
    )?;
    assert_eq!(
        jobs.undo(&mut fs),
        Err(alder_fileops::journal::UndoError::Changed(p(
            "/home/test/Documents/a.txt"
        )))
    );
    assert_eq!(
        fs.read(&p("/home/test/Documents/a.txt"))?,
        b"edited after restore"
    );
    assert_eq!(fs.count()?, 0);
    Ok(())
}

#[test]
fn restore_into_recorded_can_be_undone() -> TestResult {
    let mut fs = world();
    let a = fs.trash(&p("/home/test/Documents/a.txt"))?;
    let _ = fs.trash(&p("/home/test/Documents/b.txt"))?;
    fs.remove(&p("/home/test/Documents"))?;
    fs.create_folder(&p("/home/test/Elsewhere"))?;
    let page = TrashPage::load(&fs, setting(&fs))?;
    let item = page.restore_into_recorded(&mut fs, a.id, &p("/home/test/Elsewhere"))?;
    assert_eq!(item.shown, "~/Elsewhere/a.txt");
    let recorded = item.recorded.ok_or("a recorded stamp")?;
    let mut jobs = crate::jobs::Jobs::new();
    let toast = jobs
        .record_restore(
            &[recorded],
            Some(format!("Restored “a.txt” to {}", item.shown)),
            Timestamp::from_millis(1_000),
        )?
        .ok_or("a toast")?;
    assert_eq!(toast.text.as_str(), "Restored “a.txt” to ~/Elsewhere/a.txt");
    assert_eq!(jobs.undo(&mut fs).map_err(|e| e.to_string())?, 1);
    assert!(fs.stat(&p("/home/test/Elsewhere/a.txt")).is_err());
    assert_eq!(fs.count()?, 2);
    Ok(())
}
