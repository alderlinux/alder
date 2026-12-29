//! The Trash page (#785): what is in the Trash, where each item came from, what Restore will do,
//! and the two questions that stand in front of a permanent delete.
//!
//! [`TrashPage`] is data: the port's items, the clock and a few facts the edge looked up (which
//! original folders are gone). [`TrashPage::view`] is a pure function of those, so the order, the
//! footer's sentence and "Goes in 3 days" are tested without GTK or a filesystem.
//!
//! The 30-day rule is the port's ([`alder_fileops::expires`]). [`clear_expired`] is what Files runs
//! at start and once a day while it runs, and the band's sentence says exactly that.
//!
//! Permits. A [`DeletePermit`] is made in [`PurgeAsk::answer`], from the confirm button of the
//! dialog for exactly those items, and nowhere else in this module. Restore needs none.

use std::collections::BTreeSet;

use alder_domain::Timestamp;
use alder_domain::UtcOffset;
use alder_domain::quantity::{DayTimeText, SizeText, day_and_time};
use alder_fileops::{
    DeletePermit, EntryKind, ExpiryPermit, FsError, Mtime, Name, Path, Size, Stamp, TRASH_DAYS,
    Trash, TrashId, TrashItem, TrashPlace, Tree, expires,
};
use alder_view::{
    Action, ActionId, Banner, Chip, Confirm, Emphasis, IconName, Label, Text, Tone, ViewError,
};

use crate::Grove;
use crate::messages::bytes;

/// An item with this many days or fewer left says so on its row.
pub const FEW_DAYS: u64 = 7;

/// Ids of the page's actions, shared by the buttons and (when it lands) the palette (#408).
pub const RESTORE: &str = "trash.restore";
pub const PURGE: &str = "trash.purge";
pub const EMPTY: &str = "trash.empty";
/// The confirmations' buttons.
pub const ACTION_PURGE: &str = "trash-purge-confirm";
pub const ACTION_EMPTY: &str = "trash-empty-confirm";
pub const ACTION_KEEP: &str = "trash-keep";

/// Everything the page needs to know about the world that is not an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    /// The user's home, what `~` means outside a grove.
    pub home: Option<Path>,
    /// The groves, for the chip and for what `~` means inside one.
    pub groves: Vec<Grove>,
    /// The time the page is drawn at.
    pub now: Timestamp,
    /// The viewer's offset from UTC.
    pub offset: UtcOffset,
}

impl crate::State {
    /// What the Trash page needs from this window: its home and its groves, with the time.
    pub fn trash_setting(&self, now: Timestamp, offset: UtcOffset) -> Setting {
        Setting {
            home: self.places.home.clone(),
            groves: self.places.groves.clone().unwrap_or_default(),
            now,
            offset,
        }
    }
}

/// The Trash page of one window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashPage {
    /// In display order.
    items: Vec<TrashItem>,
    /// Items whose original folder is no longer there: Restore must ask where.
    missing: BTreeSet<TrashId>,
    setting: Setting,
    selected: BTreeSet<TrashId>,
}

/// One row, ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowView {
    /// The item.
    pub id: TrashId,
    /// Its name.
    pub name: Text,
    /// Folder or file, for the icon.
    pub kind: EntryKind,
    /// Accessible name of the whole row.
    pub label: Label,
    /// The folder it was deleted from, with `~` for home (or the grove's home).
    pub from: Text,
    /// The grove's chip, for an item from a grove's own Trash.
    pub chip: Option<Chip>,
    /// When it was deleted.
    pub deleted: DayTimeText,
    /// Its size.
    pub size: SizeText,
    /// "Goes in 5 days", or what a grove's Trash is.
    pub note: Option<Text>,
    /// Whether to draw selection.
    pub selected: bool,
}

/// The footer: the count (or the selection) and what Restore will do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Foot {
    /// "7 items" or "2 selected", the bold part.
    pub lead: Text,
    /// Their total size.
    pub size: Text,
    /// What Restore will do; only with a selection.
    pub sentence: Option<Text>,
}

/// The whole page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashView {
    /// The band: count, total size, the 30-day rule, Empty Trash….
    pub band: Banner,
    /// Newest first.
    pub rows: Vec<RowView>,
    /// The footer.
    pub foot: Foot,
    /// Restore, primary; offered with a selection.
    pub restore: Action,
    /// Delete permanently…; offered with a selection.
    pub purge: Action,
    /// Whether anything is selected.
    pub has_selection: bool,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

fn total(items: &[&TrashItem]) -> Size {
    items.iter().fold(Size::new(0), |sum, i| {
        sum.checked_add(i.size).unwrap_or(sum)
    })
}

fn quoted(name: &str) -> String {
    format!("“{name}”")
}

fn name_of(item: &TrashItem) -> &str {
    item.original.name().map_or("", Name::as_str)
}

impl TrashPage {
    /// The page for these items. The order is newest deleted first, then by name.
    pub fn new(mut items: Vec<TrashItem>, missing: BTreeSet<TrashId>, setting: Setting) -> Self {
        items.sort_by(|a, b| {
            b.deleted
                .cmp(&a.deleted)
                .then_with(|| name_of(a).cmp(name_of(b)))
                .then_with(|| a.id.cmp(&b.id))
        });
        let ids: BTreeSet<_> = items.iter().map(|i| i.id).collect();
        Self {
            missing: missing.into_iter().filter(|id| ids.contains(id)).collect(),
            items,
            setting,
            selected: BTreeSet::new(),
        }
    }

    /// Reads the Trash through the ports: the items, and for each whether its folder is there.
    ///
    /// # Errors
    /// What listing the Trash failed with.
    pub fn load<F: Tree + Trash>(fs: &F, setting: Setting) -> Result<Self, FsError> {
        let items = fs.items()?;
        let missing = items
            .iter()
            .filter(|item| {
                !item
                    .original
                    .parent()
                    .is_some_and(|dir| fs.stat(&dir).is_ok_and(|e| e.kind == EntryKind::Folder))
            })
            .map(|item| item.id)
            .collect();
        Ok(Self::new(items, missing, setting))
    }

    /// Replaces the selection; ids that are not on the page are dropped.
    pub fn select(&mut self, ids: impl IntoIterator<Item = TrashId>) {
        let here: BTreeSet<_> = self.items.iter().map(|i| i.id).collect();
        self.selected = ids.into_iter().filter(|id| here.contains(id)).collect();
    }

    /// The selected items, in display order.
    pub fn selection(&self) -> Vec<TrashId> {
        self.chosen().iter().map(|i| i.id).collect()
    }

    /// How many items there are.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the Trash is empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items in display order.
    pub fn items(&self) -> &[TrashItem] {
        &self.items
    }

    /// The time the page is drawn at.
    pub fn now(&self) -> Timestamp {
        self.setting.now
    }

    fn chosen(&self) -> Vec<&TrashItem> {
        self.items
            .iter()
            .filter(|i| self.selected.contains(&i.id))
            .collect()
    }

    fn grove(&self, item: &TrashItem) -> Option<&Grove> {
        match &item.place {
            TrashPlace::Grove(name) => self.setting.groves.iter().find(|g| g.info.name == *name),
            TrashPlace::Computer | TrashPlace::Drive(_) => None,
        }
    }

    /// `~/Projects`: the folder the item was in, `~` being the grove's home for a grove's item
    /// and the user's home otherwise.
    fn from(&self, item: &TrashItem) -> String {
        let dir = item.original.parent().unwrap_or_else(Path::root);
        let base = match &item.place {
            TrashPlace::Grove(_) => self.grove(item).map(|g| &g.home),
            TrashPlace::Computer | TrashPlace::Drive(_) => self.setting.home.as_ref(),
        };
        if let Some(base) = base {
            if &dir == base {
                return "~".to_owned();
            }
            if dir.is_below(base)
                && let Some(rest) = dir.names().get(base.names().len()..)
            {
                let rest: Vec<&str> = rest.iter().map(Name::as_str).collect();
                return format!("~/{}", rest.join("/"));
            }
        }
        dir.to_string()
    }

    fn days_left(&self, item: &TrashItem) -> u64 {
        expires(item, Mtime::new(self.setting.now.millis()))
    }

    fn note(&self, item: &TrashItem) -> Option<Text> {
        let days = self.days_left(item);
        if (1..=FEW_DAYS).contains(&days) {
            return Some(Text::new(format!(
                "Goes in {}",
                plural(usize::try_from(days).unwrap_or(usize::MAX), "day", "days")
            )));
        }
        matches!(item.place, TrashPlace::Grove(_))
            .then(|| Text::new("The grove’s Trash, kept for the grove"))
    }

    fn row(&self, item: &TrashItem) -> Result<RowView, ViewError> {
        let name = name_of(item);
        let from = self.from(item);
        let deleted = day_and_time(
            self.setting.now,
            Timestamp::from_millis(item.deleted.millis()),
            self.setting.offset,
        );
        let size = bytes(item.size);
        Ok(RowView {
            id: item.id,
            name: Text::new(name),
            kind: item.kind,
            label: Label::new(format!("{name}, deleted from {from}, {deleted}, {size}"))?,
            from: Text::new(from),
            chip: self.grove(item).map(Grove::chip),
            deleted,
            size,
            note: self.note(item),
            selected: self.selected.contains(&item.id),
        })
    }

    /// What Restore will do with the selection, in one sentence.
    fn sentence(&self, chosen: &[&TrashItem]) -> Option<Text> {
        let first = chosen.first()?;
        let gone = chosen
            .iter()
            .filter(|i| self.missing.contains(&i.id))
            .count();
        let words = if gone == 0 {
            format!(
                "{} returns to {}; its folder is still there",
                quoted(name_of(first)),
                self.from(first)
            )
        } else if chosen.len() == 1 {
            format!(
                "{}’s folder, {}, is gone; you will choose where it goes",
                quoted(name_of(first)),
                self.from(first)
            )
        } else {
            format!(
                "{} of these have no folder to return to; you will choose where they go",
                gone
            )
        };
        Some(Text::new(words))
    }

    /// The page, from the items and the clock.
    ///
    /// # Errors
    /// Only a malformed label, which the fixed text here never has.
    pub fn view(&self) -> Result<TrashView, ViewError> {
        let everything: Vec<&TrashItem> = self.items.iter().collect();
        let chosen = self.chosen();
        let mut empty = Action::new(
            ActionId::new(EMPTY)?,
            Text::new("Empty Trash…"),
            Label::new("Empty Trash…")?,
        );
        empty.emphasis = Emphasis::Danger;
        empty.enabled = !self.is_empty();
        let detail = if self.is_empty() {
            "The Trash is empty.".to_owned()
        } else {
            format!(
                "{}, {}. Items go for good {TRASH_DAYS} days after they were deleted.",
                plural(self.len(), "item", "items"),
                bytes(total(&everything))
            )
        };
        let band = Banner {
            tone: Tone::Neutral,
            icon: Some(IconName::new("trash-2")?),
            title: Text::new("Trash"),
            detail: Some(Text::new(detail)),
            actions: vec![empty],
        };
        let mut restore = Action::new(
            ActionId::new(RESTORE)?,
            Text::new("Restore"),
            Label::new("Restore the selected items")?,
        )
        .with_icon(IconName::new("undo-2")?);
        restore.emphasis = Emphasis::Primary;
        let mut purge = Action::new(
            ActionId::new(PURGE)?,
            Text::new("Delete permanently…"),
            Label::new("Delete the selected items permanently…")?,
        );
        purge.emphasis = Emphasis::Danger;
        let foot = if chosen.is_empty() {
            Foot {
                lead: Text::new(plural(self.len(), "item", "items")),
                size: Text::new(bytes(total(&everything)).to_string()),
                sentence: None,
            }
        } else {
            Foot {
                lead: Text::new(format!("{} selected", chosen.len())),
                size: Text::new(bytes(total(&chosen)).to_string()),
                sentence: self.sentence(&chosen),
            }
        };
        let rows = self
            .items
            .iter()
            .map(|i| self.row(i))
            .collect::<Result<_, _>>()?;
        Ok(TrashView {
            band,
            rows,
            foot,
            restore,
            purge,
            has_selection: !chosen.is_empty(),
        })
    }

    /// The question before Delete permanently, for the selection. `None` with nothing selected.
    pub fn ask_purge(&self) -> Option<PurgeAsk> {
        let chosen = self.chosen();
        (!chosen.is_empty()).then(|| PurgeAsk {
            ids: chosen.iter().map(|i| i.id).collect(),
            what: match chosen.as_slice() {
                [one] => What::One(name_of(one).to_owned()),
                many => What::Some(many.len()),
            },
        })
    }

    /// The question before Empty Trash. `None` when it is already empty.
    pub fn ask_empty(&self) -> Option<PurgeAsk> {
        let everything: Vec<&TrashItem> = self.items.iter().collect();
        (!self.is_empty()).then(|| PurgeAsk {
            ids: self.items.iter().map(|i| i.id).collect(),
            what: What::All(self.len(), bytes(total(&everything)).to_string()),
        })
    }

    /// Restores the selection (or `ids`): items whose folder is there go back; the rest come
    /// back in [`Restored::ask`] for the edge to ask where. Nothing here deletes anything.
    pub fn restore<F: Tree + Trash>(&self, fs: &mut F, ids: &[TrashId]) -> Restored {
        let mut report = Restored::default();
        for id in ids {
            let Some(item) = self.items.iter().find(|i| i.id == *id) else {
                continue;
            };
            let name = name_of(item).to_owned();
            if self.missing.contains(id) {
                report.ask.push((*id, name));
                continue;
            }
            match fs.restore(*id) {
                Ok(path) => {
                    if let Ok(entry) = fs.stat(&path) {
                        report.recorded.push((path.clone(), entry.stamp));
                    }
                    report.restored.push((name, self.show(&path)));
                }
                // Gone between the listing and now: ask, do not guess.
                Err(FsError::NotFound(_)) => report.ask.push((*id, name)),
                Err(error) => report.failed.push((name, error)),
            }
        }
        report
    }

    /// `~/Projects/draft-site` for where something went.
    fn show(&self, path: &Path) -> String {
        match &self.setting.home {
            Some(home) if path.is_below(home) => path
                .names()
                .get(home.names().len()..)
                .map(|rest| rest.iter().map(Name::as_str).collect::<Vec<_>>().join("/"))
                .map_or_else(|| path.to_string(), |rest| format!("~/{rest}")),
            _ => path.to_string(),
        }
    }

    /// Puts one item into the folder the person chose, under its own name.
    ///
    /// # Errors
    /// The port's: the folder is not one, the name is taken there.
    pub fn restore_into<F: Trash>(
        &self,
        fs: &mut F,
        id: TrashId,
        folder: &Path,
    ) -> Result<String, FsError> {
        fs.restore_to(id, folder).map(|path| self.show(&path))
    }

    /// Puts one item into the folder the person chose, under its own name, and captures its
    /// [`Stamp`] for the undo journal (#1221).
    ///
    /// # Errors
    /// The port's: the folder is not one, the name is taken there.
    pub fn restore_into_recorded<F: Tree + Trash>(
        &self,
        fs: &mut F,
        id: TrashId,
        folder: &Path,
    ) -> Result<RestoredItem, FsError> {
        let path = fs.restore_to(id, folder)?;
        let shown = self.show(&path);
        let recorded = fs.stat(&path).ok().map(|entry| (path, entry.stamp));
        Ok(RestoredItem { shown, recorded })
    }
}

/// One item restored into a chosen folder, with its stamp for Undo (#1221).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoredItem {
    /// Where it went, shortened with `~`.
    pub shown: String,
    /// Restored path and stamp right after restoring, for the undo journal.
    pub recorded: Option<(Path, Stamp)>,
}

/// What a restore did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restored {
    /// Name and where it went.
    pub restored: Vec<(String, String)>,
    /// Restored paths and stamps right after restoring, for the undo journal (#1221).
    pub recorded: Vec<(Path, Stamp)>,
    /// Items with no folder to go back to: ask where.
    pub ask: Vec<(TrashId, String)>,
    /// Items the port refused, with why.
    pub failed: Vec<(String, FsError)>,
}

impl Restored {
    /// The words for a toast, `None` when there is nothing to say yet (everything is waiting
    /// for an answer).
    pub fn toast(&self) -> Option<(String, Tone)> {
        if let Some((name, error)) = self.failed.first() {
            let why = if matches!(error, FsError::Exists(_)) {
                "something with that name is already there".to_owned()
            } else if matches!(error, FsError::PermissionDenied(_)) {
                "you do not have permission".to_owned()
            } else {
                error.to_string()
            };
            return Some((
                format!("Could not restore {}: {why}.", quoted(name)),
                Tone::Danger,
            ));
        }
        match self.restored.as_slice() {
            [] => None,
            [(name, to)] => Some((format!("Restored {} to {to}", quoted(name)), Tone::Neutral)),
            many => Some((
                format!("Restored {}", plural(many.len(), "item", "items")),
                Tone::Neutral,
            )),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum What {
    One(String),
    Some(usize),
    All(usize, String),
}

/// The confirmation of a permanent delete or of Empty Trash, for exactly these items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PurgeAsk {
    ids: Vec<TrashId>,
    what: What,
}

impl PurgeAsk {
    /// The items this question is about.
    pub fn ids(&self) -> &[TrashId] {
        &self.ids
    }

    /// The dialog. It says there is no undo.
    ///
    /// # Errors
    /// Only a malformed label, which the fixed text here never has.
    pub fn view(&self) -> Result<Confirm, ViewError> {
        let (title, body, id, text) = match &self.what {
            What::One(name) => (
                format!("Delete {} permanently?", quoted(name)),
                "This cannot be undone.".to_owned(),
                ACTION_PURGE,
                "Delete permanently",
            ),
            What::Some(n) => (
                format!("Delete {n} items permanently?"),
                "This cannot be undone.".to_owned(),
                ACTION_PURGE,
                "Delete permanently",
            ),
            What::All(n, size) => (
                "Empty the Trash?".to_owned(),
                format!(
                    "{} ({size}) will be deleted for good. This cannot be undone.",
                    plural(*n, "item", "items")
                ),
                ACTION_EMPTY,
                "Empty Trash",
            ),
        };
        let mut confirm = Action::new(ActionId::new(id)?, Text::new(text), Label::new(text)?);
        confirm.emphasis = Emphasis::Danger;
        let keep = Action::new(
            ActionId::new(ACTION_KEEP)?,
            Text::new("Cancel"),
            Label::new("Cancel, keep the items")?,
        );
        Confirm::new(Text::new(title), Text::new(body), confirm, keep)
    }

    /// The only place this module makes a [`DeletePermit`]: the confirm button of this dialog.
    pub fn answer(self, pressed: &ActionId) -> Option<Purge> {
        let confirms = matches!(pressed.as_str(), ACTION_PURGE | ACTION_EMPTY);
        (confirms && !self.ids.is_empty()).then(|| Purge {
            all: matches!(self.what, What::All(..)),
            ids: self.ids,
            permit: DeletePermit::confirmed(),
        })
    }
}

/// A permanent delete the person confirmed.
#[derive(Clone, Debug)]
pub struct Purge {
    ids: Vec<TrashId>,
    all: bool,
    permit: DeletePermit,
}

/// What a permanent delete did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Purged {
    /// How many items it covered.
    pub asked: usize,
    /// Why it stopped, if it did; what was removed before is gone and the rest stays listed.
    pub failure: Option<FsError>,
}

impl Purged {
    /// The words for a toast.
    pub fn toast(&self) -> (String, Tone) {
        match &self.failure {
            Some(error) => (
                format!(
                    "Could not delete everything: {error}. What is left is still in the Trash."
                ),
                Tone::Danger,
            ),
            None if self.asked == 1 => ("Deleted 1 item permanently".to_owned(), Tone::Neutral),
            None => (
                format!("Deleted {} items permanently", self.asked),
                Tone::Neutral,
            ),
        }
    }
}

impl Purge {
    /// Removes the items for good. Empty Trash is the port's `empty`; otherwise item by item,
    /// stopping at the first failure.
    pub fn run<F: Trash>(self, fs: &mut F) -> Purged {
        let asked = self.ids.len();
        let result = if self.all {
            fs.empty(self.permit)
        } else {
            self.ids
                .iter()
                .try_for_each(|id| fs.purge(*id, self.permit))
        };
        Purged {
            asked,
            failure: result.err(),
        }
    }
}

/// Clears what has been in the Trash for 30 days or more, as the band says. Run at start and once
/// a day while Files runs. Returns how many items it removed and the first failure, if any; one
/// item failing does not stop the others.
pub fn clear_expired<F: Trash>(fs: &mut F, now: Timestamp) -> (usize, Option<FsError>) {
    let items = match fs.items() {
        Ok(items) => items,
        Err(error) => return (0, Some(error)),
    };
    let now = Mtime::new(now.millis());
    let (mut removed, mut first) = (0_usize, None);
    for item in &items {
        if let Some(permit) = ExpiryPermit::for_item(item, now) {
            match fs.purge_expired(permit) {
                Ok(()) => removed = removed.saturating_add(1),
                Err(error) => first = first.or(Some(error)),
            }
        }
    }
    (removed, first)
}
