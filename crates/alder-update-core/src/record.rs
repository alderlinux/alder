//! The persisted record: what was announced, what was rolled back from, what was asked for.
//!
//! A version number and named fields. A later version only adds fields, so an older build that a
//! rollback brought back reads what it knows and says the record is newer. It writes version 1
//! again, without the added fields. A damaged file is treated as empty, and said so.

use alder_domain::ImageDigest;
use alder_fileops::save::{SaveError, load, save, save_new};
use alder_fileops::{FsError, Path, Tree};
use alder_update_kernel::{Digest, Health, Record};
use serde_json::{Value, json};

use crate::{from_kernel, to_kernel};

/// The version this build writes.
pub const RECORD_VERSION: u64 = 1;

/// What reading the record found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Loaded {
    /// There is none yet.
    Absent,
    /// A record of this version.
    Read,
    /// A record a later build wrote; the fields this one knows were read.
    Newer(u64),
    /// Not a record. It counts as empty, and the next save replaces it. The text says why.
    Damaged(&'static str),
}

/// The record's file, written through a [`Tree`] with the save protocol of `alder-fileops`:
/// a temporary file, synced, renamed over the old one. So the file holds the old record or the
/// new one. The folder must exist.
#[derive(Debug)]
pub struct RecordFile<T> {
    tree: T,
    path: Path,
}

fn digests(document: &Value, name: &str) -> Option<Vec<Digest>> {
    document.get(name)?.as_array()?.iter().map(digest).collect()
}

fn digest(value: &Value) -> Option<Digest> {
    to_kernel(&ImageDigest::parse(value.as_str()?).ok()?)
}

fn decode_health(value: &Value) -> Option<Health> {
    let obj = value.as_object()?;
    let d = digest(obj.get("digest")?)?;
    match obj.get("state")?.as_str()? {
        "confirmed" => Some(Health::Confirmed(d)),
        "on_trial" => {
            let n = obj.get("failed_sign_ins")?.as_u64()?;
            let failed = u8::try_from(n).ok()?;
            Some(Health::OnTrial(d, failed))
        }
        _ => None,
    }
}

/// The record in `bytes`. Total over arbitrary bytes.
#[tauten::pure]
fn decode(bytes: &[u8]) -> (Record, Loaded) {
    let damaged = |why| (Record::default(), Loaded::Damaged(why));
    let Ok(document) = serde_json::from_slice::<Value>(bytes) else {
        return damaged("not JSON");
    };
    let Some(version) = document.get("version").and_then(Value::as_u64) else {
        return damaged("no version");
    };
    if version == 0 {
        return damaged("no such version");
    }
    let (Some(rejected), Some(notified)) = (
        digests(&document, "rejected"),
        digests(&document, "notified"),
    ) else {
        return damaged("a list of digests is missing or wrong");
    };
    let asked = match document.get("asked") {
        None | Some(Value::Null) => None,
        Some(value) => match digest(value) {
            Some(d) => Some(d),
            None => return damaged("`asked` is not a digest"),
        },
    };
    // Pre-trial records omit `health`, `confirmed`, and `pending_rollback_notice`:
    // `health: None` causes the kernel to treat the booted image as `Confirmed`.
    let health = match document.get("health") {
        None | Some(Value::Null) => None,
        Some(value) => match decode_health(value) {
            Some(h) => Some(h),
            None => return damaged("`health` is malformed"),
        },
    };
    let confirmed = match document.get("confirmed") {
        None | Some(Value::Null) => Vec::new(),
        Some(value) => match value
            .as_array()
            .and_then(|a| a.iter().map(digest).collect())
        {
            Some(ds) => ds,
            None => return damaged("`confirmed` is not a list of digests"),
        },
    };
    let pending_rollback_notice = match document.get("pending_rollback_notice") {
        None | Some(Value::Null) => None,
        Some(value) => match digest(value) {
            Some(d) => Some(d),
            None => return damaged("`pending_rollback_notice` is not a digest"),
        },
    };
    let loaded = if version > RECORD_VERSION {
        Loaded::Newer(version)
    } else {
        Loaded::Read
    };
    let record = Record {
        rejected,
        notified,
        asked,
        health,
        confirmed,
        pending_rollback_notice,
    };
    (record, loaded)
}

fn encode(record: &Record) -> Vec<u8> {
    let text = |d: &Digest| from_kernel(*d).map(|d| d.as_str().to_owned());
    let list = |ds: &[Digest]| ds.iter().filter_map(text).collect::<Vec<_>>();
    let health = record.health.and_then(|h| match h {
        Health::Confirmed(d) => Some(json!({
            "state": "confirmed",
            "digest": text(&d)?,
        })),
        Health::OnTrial(d, failed_sign_ins) => Some(json!({
            "state": "on_trial",
            "digest": text(&d)?,
            "failed_sign_ins": failed_sign_ins,
        })),
    });
    json!({
        "version": RECORD_VERSION,
        "rejected": list(&record.rejected),
        "notified": list(&record.notified),
        "asked": record.asked.as_ref().and_then(text),
        "health": health,
        "confirmed": list(&record.confirmed),
        "pending_rollback_notice": record.pending_rollback_notice.as_ref().and_then(text),
    })
    .to_string()
    .into_bytes()
}

impl<T: Tree> RecordFile<T> {
    /// The record at `path`.
    pub const fn new(tree: T, path: Path) -> Self {
        Self { tree, path }
    }

    /// Reads it.
    ///
    /// # Errors
    ///
    /// The file is there and cannot be read. That is not "empty": saving over it could lose it.
    pub fn load(&self) -> Result<(Record, Loaded), FsError> {
        match self.tree.read(&self.path) {
            Ok(bytes) => Ok(decode(&bytes)),
            Err(FsError::NotFound(_)) => Ok((Record::default(), Loaded::Absent)),
            Err(e) => Err(e),
        }
    }

    /// Replaces it, durably.
    ///
    /// # Errors
    ///
    /// The old record, if any, is still there.
    pub fn save(&mut self, record: &Record) -> Result<(), FsError> {
        let bytes = encode(record);
        let saved = match load(&self.tree, &self.path) {
            Ok(old) => save(&mut self.tree, &self.path, &bytes, &old.stamp, None),
            Err(FsError::NotFound(_)) => save_new(&mut self.tree, &self.path, &bytes),
            Err(e) => return Err(e),
        };
        match saved {
            Ok(_) => self.tree.sync(&self.path),
            Err(SaveError::Failed { error, .. }) => Err(error),
            // Nobody else writes this file.
            Err(SaveError::Changed { .. } | SaveError::Deleted) => Err(FsError::Interrupted),
        }
    }

    /// The tree, for a restart in a test.
    pub fn into_tree(self) -> T {
        self.tree
    }

    /// The tree, for a test to damage or fail.
    pub const fn tree_mut(&mut self) -> &mut T {
        &mut self.tree
    }
}
