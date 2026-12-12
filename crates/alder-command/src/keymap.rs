use std::collections::BTreeMap;

use alder_view::{ActionId, Lead, PaletteEntry};

use crate::rank::{Candidate, Provider};
use crate::{Chord, Command, CommandError, CommandId, CommandTable, Context};

/// Fails with [`CommandError::Ambiguous`] if two enabled commands share a context and a
/// chord, where `chord_of` says which chord each command answers.
pub(crate) fn check_unambiguous<'a>(
    commands: &'a [Command],
    chord_of: impl Fn(&'a Command) -> Option<&'a Chord>,
) -> Result<(), CommandError> {
    let mut seen: BTreeMap<(&Context, &Chord), &CommandId> = BTreeMap::new();
    for c in commands.iter().filter(|c| c.enabled()) {
        let Some(chord) = chord_of(c) else { continue };
        if let Some(first) = seen.insert((c.context(), chord), c.id()) {
            return Err(CommandError::Ambiguous {
                context: c.context().clone(),
                chord: chord.clone(),
                first: first.clone(),
                second: c.id().clone(),
            });
        }
    }
    Ok(())
}

/// A table's chords with the user's overrides applied.
///
/// An override is `Some(chord)` (rebind) or `None` (unbind); a command with no override
/// answers its default. A keymap is immutable: [`with_override`](Keymap::with_override)
/// and [`reset`](Keymap::reset) return a new one, or refuse and leave the old one as it
/// was, so a keymap that exists is unambiguous (KB1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    table: CommandTable,
    overrides: BTreeMap<CommandId, Option<Chord>>,
}

impl Keymap {
    /// Applies `overrides` to `table`. An override for a command the table does not have
    /// is [`CommandError::UnknownCommand`] (filter a stored file against
    /// [`CommandTable::get`] first when an app update may have removed commands); a
    /// result with two enabled commands on one chord in one context is
    /// [`CommandError::Ambiguous`].
    pub fn new(
        table: CommandTable,
        overrides: impl IntoIterator<Item = (CommandId, Option<Chord>)>,
    ) -> Result<Self, CommandError> {
        let overrides: BTreeMap<_, _> = overrides.into_iter().collect();
        if let Some(id) = overrides.keys().find(|id| table.get(id).is_none()) {
            return Err(CommandError::UnknownCommand(id.clone()));
        }
        let keymap = Self { table, overrides };
        check_unambiguous(keymap.table.commands(), |c| keymap.chord_of(c.id()))?;
        Ok(keymap)
    }

    /// The table underneath.
    pub fn table(&self) -> &CommandTable {
        &self.table
    }

    /// The overrides, for the app to persist.
    pub fn overrides(&self) -> impl Iterator<Item = (&CommandId, Option<&Chord>)> {
        self.overrides
            .iter()
            .map(|(id, chord)| (id, chord.as_ref()))
    }

    /// The chord that runs `id` now: its override, else its default.
    pub fn chord_of(&self, id: &CommandId) -> Option<&Chord> {
        match self.overrides.get(id) {
            Some(over) => over.as_ref(),
            None => self.table.get(id).and_then(Command::chord),
        }
    }

    /// Rebinds (`Some`) or unbinds (`None`) one command. Refused with
    /// [`CommandError::InTheWay`], naming the command that already answers the chord,
    /// when an enabled command of the same context has it.
    pub fn with_override(
        &self,
        id: &CommandId,
        chord: Option<Chord>,
    ) -> Result<Self, CommandError> {
        self.change(id, Some(chord))
    }

    /// Puts one command back to its default chord, with the same refusal.
    pub fn reset(&self, id: &CommandId) -> Result<Self, CommandError> {
        self.change(id, None)
    }

    fn change(&self, id: &CommandId, over: Option<Option<Chord>>) -> Result<Self, CommandError> {
        let command = self
            .table
            .get(id)
            .ok_or_else(|| CommandError::UnknownCommand(id.clone()))?;
        let mut next = self.clone();
        match over {
            Some(o) => next.overrides.insert(id.clone(), o),
            None => next.overrides.remove(id),
        };
        let chord = next.chord_of(id);
        if let (true, Some(chord)) = (command.enabled(), chord) {
            let clash = self.table.commands().iter().find(|other| {
                other.id() != id
                    && other.enabled()
                    && other.context() == command.context()
                    && next.chord_of(other.id()) == Some(chord)
            });
            if let Some(other) = clash {
                return Err(CommandError::InTheWay {
                    command: id.clone(),
                    chord: chord.clone(),
                    context: command.context().clone(),
                    in_the_way: other.id().clone(),
                });
            }
        }
        Ok(next)
    }

    /// The command a chord runs. `contexts` are the active contexts, innermost first; the
    /// first one with an enabled command on `chord` wins.
    pub fn resolve(&self, contexts: &[Context], chord: &Chord) -> Option<&CommandId> {
        contexts.iter().find_map(|ctx| {
            self.table
                .commands()
                .iter()
                .find(|c| c.enabled() && c.context() == ctx && self.chord_of(c.id()) == Some(chord))
                .map(Command::id)
        })
    }

    /// Every enabled command as a palette entry, in the table's order, with the chord that
    /// runs it beside it (KB2).
    pub fn palette(&self) -> Result<Vec<PaletteEntry>, CommandError> {
        Ok(self.candidates()?.into_iter().map(|c| c.entry).collect())
    }
}

impl Provider for Keymap {
    fn candidates(&self) -> Result<Vec<Candidate>, CommandError> {
        let mut out = Vec::new();
        for c in self.table.commands().iter().filter(|c| c.enabled()) {
            let keys = match self.chord_of(c.id()) {
                Some(chord) => chord.keycaps()?,
                None => Vec::new(),
            };
            out.push(Candidate {
                entry: PaletteEntry {
                    id: ActionId::new(c.id().as_str())?,
                    lead: Lead::None,
                    title: alder_view::Text::new(c.title().as_str()),
                    marks: alder_view::Marks::none(),
                    subtitle: c.subtitle().cloned(),
                    chip: None,
                    keys,
                    label: c.title().clone(),
                    enabled: true,
                },
                keywords: c.keywords().to_vec(),
            });
        }
        Ok(out)
    }
}
