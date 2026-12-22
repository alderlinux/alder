use super::*;

fn label(s: &str) -> Label {
    Label::new(s).unwrap()
}

fn action(id: &str) -> Action {
    Action::new(ActionId::new(id).unwrap(), Text::new(id), label(id))
}

fn row(id: &str) -> Row {
    Row {
        id: RowId::new(id).unwrap(),
        lead: Lead::None,
        title: Text::new(id),
        subtitle: None,
        trailing: Trailing::None,
        label: label(id),
        enabled: true,
    }
}

fn section(ids: &[&str]) -> Section {
    Section {
        heading: None,
        rows: ids.iter().map(|i| row(i)).collect(),
    }
}

#[test]
fn label_refuses_empty_and_blank() {
    assert_eq!(Label::new(""), Err(ViewError::EmptyLabel));
    assert_eq!(Label::new("  \t"), Err(ViewError::EmptyLabel));
    assert_eq!(
        Label::new("Eject KINGSTON").unwrap().as_str(),
        "Eject KINGSTON"
    );
}

#[test]
fn ids_refuse_empty_and_white_space() {
    assert_eq!(ActionId::new(""), Err(ViewError::BadId));
    assert_eq!(ActionId::new("open in"), Err(ViewError::BadId));
    assert_eq!(RowId::new("a\nb"), Err(ViewError::BadId));
    assert!(ActionId::new("file.open").is_ok());
}

#[test]
fn icon_names_are_checked() {
    assert!(IconName::new("folder-git-2").is_ok());
    for bad in ["", "Folder", "a b", "x_y", "é", "folder-symbolic"] {
        assert_eq!(IconName::new(bad), Err(ViewError::BadIconName), "{bad:?}");
    }
}

#[test]
fn monogram_is_one_letter_or_digit() {
    assert_eq!(Monogram::new('U').unwrap().letter(), 'U');
    assert_eq!(Monogram::new('-'), Err(ViewError::BadMonogram));
    assert_eq!(Monogram::new(' '), Err(ViewError::BadMonogram));
}

#[test]
fn keycap_refuses_empty() {
    assert_eq!(Keycap::new(""), Err(ViewError::EmptyKeycap));
    assert_eq!(Keycap::new("↵").unwrap().as_str(), "↵");
}

#[test]
fn permille_is_bounded() {
    assert_eq!(Permille::new(1001), Err(ViewError::OutOfRange));
    assert_eq!(Permille::new(1000), Ok(Permille::FULL));
    assert_eq!(Permille::of(1, 4), Some(Permille::new(250).unwrap()));
    assert_eq!(Permille::of(9, 4), Some(Permille::FULL));
    assert_eq!(Permille::of(1, 0), None);
    assert_eq!(Permille::of(u64::MAX, 1), None);
}

#[test]
fn sidebar_refuses_duplicate_rows_across_sections() {
    let dup = Sidebar::new(
        label("Places"),
        None,
        vec![section(&["a", "b"]), section(&["b"])],
        None,
    );
    assert_eq!(dup, Err(ViewError::DuplicateRow));
}

#[test]
fn sidebar_refuses_a_selection_that_is_not_a_row() {
    let sel = Some(RowId::new("zzz").unwrap());
    let r = Sidebar::new(label("Places"), None, vec![section(&["a"])], sel);
    assert_eq!(r, Err(ViewError::UnknownSelection));
}

#[test]
fn sidebar_accepts_and_exposes_what_it_was_given() {
    let sel = Some(RowId::new("b").unwrap());
    let s = Sidebar::new(
        label("Places"),
        None,
        vec![section(&["a"]), section(&["b"])],
        sel.clone(),
    )
    .unwrap();
    assert_eq!(s.selected(), sel.as_ref());
    assert_eq!(s.sections().len(), 2);
    assert_eq!(s.label().as_str(), "Places");
    assert!(s.brand().is_none());
    let none = Sidebar::new(label("Places"), None, vec![], None).unwrap();
    assert!(none.selected().is_none());
}

#[test]
fn confirm_refuses_one_action_for_both_buttons() {
    let r = Confirm::new(Text::new("t"), Text::new("b"), action("go"), action("go"));
    assert_eq!(r, Err(ViewError::SameAction));
    let ok = Confirm::new(Text::new("t"), Text::new("b"), action("go"), action("stop")).unwrap();
    assert_eq!(ok.confirm().id.as_str(), "go");
    assert_eq!(ok.cancel().id.as_str(), "stop");
    assert_eq!(ok.title().as_str(), "t");
    assert_eq!(ok.body().as_str(), "b");
}

#[test]
fn conflict_needs_a_way_out() {
    let side = || Side {
        heading: Text::new("Already here"),
        detail: Text::new("2.4 MB"),
    };
    let none = Conflict::new(Text::new("t"), side(), side(), vec![], None);
    assert_eq!(none, Err(ViewError::NoChoices));
    let ok = Conflict::new(
        Text::new("t"),
        side(),
        side(),
        vec![action("skip")],
        Some(label("All")),
    )
    .unwrap();
    assert_eq!(ok.choices().len(), 1);
    assert_eq!(ok.apply_to_rest().map(Label::as_str), Some("All"));
    assert_eq!(ok.existing(), ok.incoming());
    assert_eq!(ok.title().as_str(), "t");
}

#[test]
fn action_builders_change_one_thing_each() {
    let a = action("x");
    assert!(a.enabled && a.icon.is_none() && a.emphasis == Emphasis::Plain);
    let b = a
        .clone()
        .with_emphasis(Emphasis::Danger)
        .disabled()
        .with_icon(IconName::new("trash").unwrap());
    assert!(!b.enabled);
    assert_eq!(b.emphasis, Emphasis::Danger);
    assert_eq!(b.icon.as_ref().map(IconName::as_str), Some("trash"));
    assert_eq!(b.id, a.id);
}

/// The dyes and series slots are the tokens', in the tokens' order: a drift guard.
#[test]
fn dyes_and_slots_match_the_tokens() {
    let tokens = include_str!("../../../design/tokens.json");
    let grove = tokens
        .split("\"grove\"")
        .nth(1)
        .and_then(|s| s.split('}').next())
        .unwrap();
    for dye in Dye::ALL {
        assert!(grove.contains(&format!("\"{}\"", dye.token())), "{dye:?}");
    }
    assert_eq!(grove.matches("\"#").count(), Dye::ALL.len());
    let order: Vec<String> = SeriesSlot::ALL
        .iter()
        .map(|s| format!("\"{}\"", s.token()))
        .collect();
    let want = format!("\"order\": [{}]", order.join(", "));
    assert!(tokens.contains(&want), "{want}");
}

#[test]
fn views_compare_and_clone() {
    let toast = Toast {
        text: Text::new("Moved 3 files"),
        tone: Tone::Ok,
        undo: Some(action("undo")),
    };
    assert_eq!(toast.clone(), toast);
    let chip = Chip::Grove {
        monogram: Monogram::new('F').unwrap(),
        dye: Dye::Fen,
        name: Text::new("rust"),
    };
    assert_ne!(
        chip,
        Chip::Pill {
            tone: Tone::Ok,
            text: Text::new("rust")
        }
    );
    let m = Meter {
        value: Permille::FULL,
        tint: Tint::Series(SeriesSlot::Memory),
        label: label("Memory"),
    };
    assert_eq!(m.clone(), m);
    let _ = format!("{:?}", ViewError::NoChoices);
    assert!(!ViewError::NoChoices.to_string().is_empty());
}

fn usage(id: &str, figures: usize) -> UsageRow {
    UsageRow {
        id: RowId::new(id).unwrap(),
        lead: Lead::None,
        title: Text::new(id),
        chip: None,
        detail: None,
        figures: (0..figures)
            .map(|_| Figure {
                text: Text::new("1"),
                sub: None,
                level: Level::Normal,
                meter: None,
            })
            .collect(),
        label: label(id),
    }
}

fn column(title: &str) -> Column {
    Column {
        title: Text::new(title),
        sortable: true,
        label: label(title),
    }
}

fn top(row: UsageRow, children: Vec<UsageRow>) -> TableRow {
    TableRow {
        row,
        children,
        expanded: false,
    }
}

#[test]
fn a_table_has_one_figure_per_column_and_unique_ids() {
    let cols = || vec![column("Memory"), column("Processor")];
    assert!(
        Table::new(
            label("T"),
            cols(),
            vec![top(usage("a", 2), vec![usage("b", 2)])],
            None
        )
        .is_ok()
    );
    assert_eq!(
        Table::new(label("T"), cols(), vec![top(usage("a", 1), vec![])], None),
        Err(ViewError::ColumnMismatch)
    );
    assert_eq!(
        Table::new(
            label("T"),
            cols(),
            vec![top(usage("a", 2), vec![usage("a", 2)])],
            None
        ),
        Err(ViewError::DuplicateRow)
    );
    let sort = |column| {
        Some(Sort {
            column,
            descending: true,
        })
    };
    assert!(Table::new(label("T"), cols(), vec![], sort(1)).is_ok());
    assert_eq!(
        Table::new(label("T"), cols(), vec![], sort(2)),
        Err(ViewError::UnknownSelection)
    );
}

#[test]
fn segments_may_not_overfill_the_bar() {
    let seg = |n| Segment {
        share: Permille::new(n).unwrap(),
        tint: Tint::Series(SeriesSlot::Memory),
    };
    assert!(SegmentedMeter::new(vec![seg(600), seg(400)], label("M")).is_ok());
    assert_eq!(
        SegmentedMeter::new(vec![seg(600), seg(401)], label("M")),
        Err(ViewError::OutOfRange)
    );
}

fn entry(id: &str) -> PaletteEntry {
    PaletteEntry {
        id: ActionId::new(id).unwrap(),
        lead: Lead::None,
        title: Text::new(id),
        marks: Marks::none(),
        subtitle: None,
        chip: None,
        keys: vec![],
        label: label(id),
        enabled: true,
    }
}

#[test]
fn a_palette_selects_one_of_its_entries() {
    let groups = || {
        vec![PaletteGroup {
            caption: None,
            entries: vec![entry("a"), entry("b")],
        }]
    };
    let make = |groups, selected: Option<&str>| {
        Palette::new(
            label("Palette"),
            label("Query"),
            Text::new(""),
            Text::new("Type"),
            groups,
            selected.map(|s| ActionId::new(s).unwrap()),
            vec![],
        )
    };
    assert!(make(groups(), Some("b")).is_ok());
    assert!(make(groups(), None).is_ok());
    assert_eq!(make(groups(), Some("z")), Err(ViewError::UnknownSelection));
    let mut dup = groups();
    dup.push(PaletteGroup {
        caption: None,
        entries: vec![entry("a")],
    });
    assert_eq!(make(dup, None), Err(ViewError::DuplicateRow));
}

#[test]
fn a_stack_must_fit_the_axis() {
    let layer = |points: &[u16]| Layer {
        series: Series {
            slot: SeriesSlot::Memory,
            name: Text::new("m"),
            label: label("m"),
            points: points.iter().map(|p| Permille::new(*p).unwrap()).collect(),
        },
        opacity: Permille::FULL,
    };
    assert!(
        StackedChart::new(
            label("M"),
            vec![layer(&[400, 500]), layer(&[600, 500])],
            vec![]
        )
        .is_ok()
    );
    assert_eq!(
        StackedChart::new(
            label("M"),
            vec![layer(&[400, 500]), layer(&[601, 500])],
            vec![]
        ),
        Err(ViewError::OutOfRange)
    );
    assert_eq!(
        StackedChart::new(label("M"), vec![layer(&[400]), layer(&[1, 2])], vec![]),
        Err(ViewError::OutOfRange)
    );
}

#[test]
fn open_in_refuses_a_repeated_item_and_open_with_a_foreign_selection() {
    let item = |id: &str| OpenItem {
        id: ActionId::new(id).unwrap(),
        job: Job::Terminal,
        readiness: Readiness::Ready,
        label: label(id),
    };
    assert!(OpenIn::new(None, vec![item("a"), item("b")]).is_ok());
    assert_eq!(
        OpenIn::new(None, vec![item("a"), item("a")]),
        Err(ViewError::DuplicateRow)
    );
    let offer = |id: &str| Offer {
        id: ActionId::new(id).unwrap(),
        lead: Lead::None,
        name: Text::new(id),
        detail: None,
        label: label(id),
    };
    let mut w = OpenWith {
        title: Text::new("Open with"),
        label: label("Open with"),
        query: Text::new(""),
        placeholder: Text::new("Search apps"),
        search_label: label("Search apps"),
        groups: vec![OfferGroup {
            heading: Text::new("Suggested"),
            note: None,
            offers: vec![offer("a")],
        }],
        other: None,
        selected: Some(ActionId::new("a").unwrap()),
        always: None,
        cancel: Text::new("Cancel"),
        open: Text::new("Open"),
    };
    assert_eq!(w.check(), Ok(()));
    w.selected = Some(ActionId::new("z").unwrap());
    assert_eq!(w.check(), Err(ViewError::UnknownSelection));
}

#[test]
fn a_table_selects_one_of_its_rows() {
    let table = || {
        Table::new(
            label("T"),
            vec![column("Memory")],
            vec![top(usage("a", 1), vec![usage("b", 1)])],
            None,
        )
        .unwrap()
    };
    assert_eq!(
        table()
            .with_selected(RowId::new("b").unwrap())
            .unwrap()
            .selected,
        Some(RowId::new("b").unwrap())
    );
    assert_eq!(
        table()
            .with_selected(RowId::new("z").unwrap())
            .map(|t| t.selected),
        Err(ViewError::UnknownSelection)
    );
}
