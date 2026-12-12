//! A grove as a record, for Home backup (#570): what `Definitions()` returns and `Rebuild` takes.
//!
//! A record is the grove's name, its image and its settings in Groves' own versioned form
//! (`{"version": 1, "options": {...}}`, the options as `groves.json` holds them). Backup carries
//! the settings and never reads them. Rebuilding is the existing Create with its inputs filled in
//! from a record: it never replaces a grove, and an adopted Distrobox box has no record.

use crate::definition::{Definition, Options};
use groves_kernel::rebuild::{self, Refusal, Taken, Wanted, SETTINGS_VERSION};
use groves_kernel::GroveId;
use serde_json::{json, Value};

/// One grove as a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// The grove's name.
    pub name: String,
    /// The image it was made from.
    pub image: String,
    /// Its settings: `{"version": 1, "options": {...}}`.
    pub settings: Value,
}

/// Why a record was not rebuilt.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RecordError {
    /// The record breaks a rule of the rebuild plan.
    #[error("the record is refused: {0:?}")]
    Refused(Refusal),
    /// The settings are not the record Groves writes.
    #[error("the settings are not readable: {0}")]
    Settings(String),
}

/// The record of a grove Groves made; `None` for an adopted box, which Groves never changes.
#[must_use]
pub fn record_of(def: &Definition) -> Option<Record> {
    if def.adopted {
        return None;
    }
    Some(Record {
        name: def.name.to_string(),
        image: def.image.to_string(),
        settings: json!({ "version": SETTINGS_VERSION, "options": def.options }),
    })
}

/// The definition to create for a record, beside the groves that exist. `fresh` is the identity
/// the grove would get. The home is `~/Groves/<name>` (kept when it is there), and the grove is
/// not the default for new tabs.
///
/// # Errors
///
/// [`RecordError`]: the name is taken, the record is newer than this Groves, the name or image
/// is not valid, or the settings cannot be read.
pub fn rebuild(
    record: &Record,
    existing: &[Definition],
    fresh: GroveId,
) -> Result<Definition, RecordError> {
    let version = record
        .settings
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| RecordError::Settings("no version".into()))?;
    let version = u32::try_from(version).unwrap_or(u32::MAX);
    let taken: Vec<Taken<'_>> = existing
        .iter()
        .map(|d| Taken {
            id: &d.id,
            name: &d.name,
        })
        .collect();
    let plan = rebuild::plan(
        &Wanted {
            name: &record.name,
            image: &record.image,
            version,
        },
        &taken,
        fresh,
    )
    .map_err(RecordError::Refused)?;
    let options: Options = serde_json::from_value(
        record
            .settings
            .get("options")
            .cloned()
            .unwrap_or(Value::Null),
    )
    .map_err(|e| RecordError::Settings(e.to_string()))?;
    Ok(Definition {
        id: plan.id,
        name: plan.name,
        image: plan.image,
        options: Options {
            default_for_tabs: false,
            ..options
        },
        adopted: false,
    })
}
