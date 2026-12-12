use alder_command::{Candidate, Chord, Command, CommandError, CommandId, Context, Provider};
use alder_view::{ActionId, Chip, IconName, Lead, PaletteEntry, Text};
use groves_core::port::GroveInfo;

use super::offer::{Offer, OpenLabel, Snapshot, offers};
use super::target::Target;
use crate::door::Place;

/// The command every "Open in ..." row is, the same in every app's table and the launcher.
const fn command_name(label: OpenLabel) -> &'static str {
    match label {
        OpenLabel::Open => "open.default",
        OpenLabel::OpenWith => "open.with",
        OpenLabel::Terminal => "open.terminal",
        OpenLabel::Editor => "open.editor",
        OpenLabel::Code => "open.code",
        OpenLabel::ShowInFiles => "open.show-in-files",
        OpenLabel::Monitor => "open.monitor",
        OpenLabel::Groves => "open.groves",
        OpenLabel::Settings => "open.settings",
        OpenLabel::Browser => "open.browser",
    }
}

/// The default chord of a label, the same in every app (claim KB1 still holds in each app's own
/// table: [`commands`] is added to it and refused if a chord is taken).
const fn default_chord(label: OpenLabel) -> Option<&'static str> {
    match label {
        OpenLabel::Terminal => Some("Ctrl+Alt+T"),
        OpenLabel::Code => Some("Ctrl+Alt+C"),
        OpenLabel::Open
        | OpenLabel::OpenWith
        | OpenLabel::Editor
        | OpenLabel::ShowInFiles
        | OpenLabel::Monitor
        | OpenLabel::Groves
        | OpenLabel::Settings
        | OpenLabel::Browser => None,
    }
}

/// The shared command for a label, in `context`: its id, its words and its default chord.
///
/// # Errors
/// [`CommandError`] if the kit or the chord grammar refuses the fixed text (it does not).
pub fn command(label: OpenLabel, context: Context) -> Result<Command, CommandError> {
    let id = CommandId::new(command_name(label))?;
    let mut c = Command::new(id, label.text(), context)?;
    if let Some(chord) = default_chord(label) {
        c = c.with_chord(Chord::parse(chord)?);
    }
    Ok(c.with_keywords(vec!["open".to_owned(), "launch".to_owned()]))
}

/// Every shared "Open in ..." command, for an app to add to its `CommandTable` (in the context
/// where the offers apply: the file list, the editor).
///
/// # Errors
/// As [`command`].
pub fn commands(context: &Context) -> Result<Vec<Command>, CommandError> {
    OpenLabel::ALL
        .iter()
        .map(|l| command(*l, context.clone()))
        .collect()
}

/// The id of the palette entry for an offer, which is what the app receives when it is run: the
/// label's command id, and `@grove` after it when the offer is placed in a grove, so the same job
/// in two places is two entries.
pub fn entry_id(offer: &Offer) -> String {
    match &offer.place {
        Place::Host => command_name(offer.label).to_owned(),
        Place::Grove(g) => format!("{}@{g}", command_name(offer.label)),
    }
}

/// The palette's "Open in ..." rows for one target, as an [`alder_command::Provider`].
///
/// It is built from data (the target, what is installed, the groves) and launches nothing:
/// running an entry is [`OpenProvider::run`], which gives back the [`Offer`] for the app to hand to
/// [`plan`](super::plan).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenProvider {
    offers: Vec<Offer>,
}

impl OpenProvider {
    /// The offers for `target`, from [`offers`].
    pub fn new(target: &Target, snap: &Snapshot, groves: &[GroveInfo]) -> Self {
        Self {
            offers: offers(target, snap, groves),
        }
    }

    /// A provider for offers the app already has (for example those of several targets).
    pub fn from_offers(offers: Vec<Offer>) -> Self {
        Self { offers }
    }

    /// The offers, in the order the rows are listed.
    pub fn offers(&self) -> &[Offer] {
        &self.offers
    }

    /// The offer an entry id from [`Provider::candidates`] stands for.
    pub fn run(&self, id: &ActionId) -> Option<&Offer> {
        self.offers.iter().find(|o| entry_id(o) == id.as_str())
    }
}

impl Provider for OpenProvider {
    fn candidates(&self) -> Result<Vec<Candidate>, CommandError> {
        let mut out = Vec::new();
        for (i, o) in self.offers.iter().enumerate() {
            let action = o.action().ok_or(CommandError::EmptyTitle)?;
            // The chord belongs to the first row of its label: two rows of one label (the same
            // job in a grove and on the host) cannot both answer it.
            let first = self
                .offers
                .iter()
                .take(i)
                .all(|earlier| earlier.label != o.label);
            let keys = match (first, default_chord(o.label)) {
                (true, Some(chord)) => Chord::parse(chord)?.keycaps()?,
                (true, None) | (false, _) => Vec::new(),
            };
            let icon = IconName::new(o.label.icon())?;
            out.push(Candidate {
                entry: PaletteEntry {
                    id: ActionId::new(entry_id(o))?,
                    lead: Lead::Icon(icon),
                    title: Text::new(o.label.text()),
                    marks: alder_view::Marks::none(),
                    subtitle: o.detail.text().map(Text::new),
                    keys,
                    chip: match &o.place {
                        // A neutral tag with the grove's name: its dye is Groves' to say.
                        Place::Grove(g) => Some(Chip::Tag {
                            icon: None,
                            text: Text::new(g.to_string()),
                        }),
                        Place::Host => None,
                    },
                    label: action.label,
                    enabled: true,
                },
                keywords: vec!["open".to_owned(), "launch".to_owned()],
            });
        }
        Ok(out)
    }
}
