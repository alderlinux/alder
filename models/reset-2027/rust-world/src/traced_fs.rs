//! Design sketch — Step 4 world before Step 5 crate wiring.
//!
//! Real filesystem interceptor (`W8`) recording observed writes and atomic
//! windows on temporary directories and emitting `froe --facts` JSONL records
//! for both `alder-updated` and `alder-lockd`.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::world::Mutant;

/// One observed-fact JSONL record matching `froe check --facts`.
#[derive(Clone, Debug, Serialize)]
pub struct FroeFactRecord {
    pub verb: String,
    pub observed_writes: Vec<String>,
    pub observed_atomic_groups: Vec<Vec<String>>,
    pub evidence: String,
}

/// Real filesystem wrapper that performs actual temp-dir writes and renames
/// while recording touched `froe` entity names and atomic windows.
pub struct TracedFs {
    root: PathBuf,
    mapper: fn(&str) -> String,
    writes: BTreeSet<String>,
    atomic_groups: Vec<BTreeSet<String>>,
    active_window: Option<BTreeSet<String>>,
}

impl TracedFs {
    /// Creates a new `TracedFs` rooted at `root` with an entity-prefix mapper.
    #[must_use]
    pub fn new(root: PathBuf, mapper: fn(&str) -> String) -> Self {
        Self {
            root,
            mapper,
            writes: BTreeSet::new(),
            atomic_groups: Vec::new(),
            active_window: None,
        }
    }

    /// Clears recorded traces between verbs while keeping on-disk state intact.
    pub fn reset_trace(&mut self) {
        self.writes.clear();
        self.atomic_groups.clear();
        self.active_window = None;
    }

    /// Opens an atomic multi-store window backed by temp-write + sync + rename.
    pub fn begin_atomic_window(&mut self) {
        self.active_window = Some(BTreeSet::new());
    }

    /// Closes and records the active atomic window if it touched multiple entities.
    pub fn commit_atomic_window(&mut self) {
        if let Some(group) = self.active_window.take()
            && !group.is_empty()
        {
            self.atomic_groups.push(group);
        }
    }

    fn record_path(&mut self, rel: &str) {
        let entity = (self.mapper)(rel);
        self.writes.insert(entity.clone());
        if let Some(window) = self.active_window.as_mut() {
            window.insert(entity);
        }
    }

    fn full_path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Writes `bytes` to `rel` on disk, syncing file data before returning.
    ///
    /// # Errors
    ///
    /// Propagates filesystem I/O errors.
    pub fn write_synced(&mut self, rel: &str, bytes: &[u8]) -> io::Result<()> {
        let path = self.full_path(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = fs::File::create(&path)?;
        io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        self.record_path(rel);
        Ok(())
    }

    /// Atomically renames `from_rel` to `to_rel` on the real filesystem.
    ///
    /// # Errors
    ///
    /// Propagates filesystem I/O errors.
    pub fn rename_atomic(&mut self, from_rel: &str, to_rel: &str) -> io::Result<()> {
        let src = self.full_path(from_rel);
        let dst = self.full_path(to_rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(src, dst)?;
        self.record_path(to_rel);
        Ok(())
    }

    /// Finishes tracing `verb` and returns its `FroeFactRecord`.
    #[must_use]
    pub fn finish_verb(&mut self, verb: &str, evidence: &str) -> FroeFactRecord {
        let observed_writes: Vec<String> = self.writes.iter().cloned().collect();
        let observed_atomic_groups: Vec<Vec<String>> = self
            .atomic_groups
            .iter()
            .filter(|g| g.len() >= 2)
            .map(|g| g.iter().cloned().collect())
            .collect();
        FroeFactRecord {
            verb: verb.to_owned(),
            observed_writes,
            observed_atomic_groups,
            evidence: evidence.to_owned(),
        }
    }
}

fn map_updated_entity(rel: &str) -> String {
    if rel.starts_with("ostree/deploy/alder") {
        "bootc_deployments".to_owned()
    } else if rel.starts_with("var/lib/alder-update/cache") {
        "staged_image_cache".to_owned()
    } else if rel.starts_with("var/lib/alder-update/record") {
        "update_record".to_owned()
    } else {
        "undeclared_home_config".to_owned()
    }
}

fn map_lockd_entity(rel: &str) -> String {
    if rel.starts_with("run/alder-lockd/lock-state") {
        "lock_gate_state".to_owned()
    } else if rel.starts_with("run/alder-lockd/display-state") {
        "display_config_state".to_owned()
    } else {
        "undeclared_home_config".to_owned()
    }
}

/// Replays every mutating verb of `alder-updated` on a real filesystem under `root`.
///
/// # Errors
///
/// Propagates filesystem I/O errors.
pub fn replay_updated_verbs(root: &Path, mutant: Mutant) -> io::Result<Vec<FroeFactRecord>> {
    let mut tfs = TracedFs::new(root.to_path_buf(), map_updated_entity);
    let mut facts = Vec::new();
    let evidence = "real-traced-fs:models/reset-2027/rust-world/tests/world_suite.rs::w8_traced_fs_passes_froe_zero_warnings_and_refuses_home_write";

    // 1. fetch_verify -> atomic [staged_image_cache]
    tfs.reset_trace();
    tfs.write_synced("var/lib/alder-update/cache/sha256-b.tmp", b"oci-layer")?;
    tfs.rename_atomic(
        "var/lib/alder-update/cache/sha256-b.tmp",
        "var/lib/alder-update/cache/sha256-b.verified",
    )?;
    facts.push(tfs.finish_verb("fetch_verify", evidence));

    // 2. stage_pinned -> atomic [bootc_deployments, update_record]
    tfs.reset_trace();
    tfs.begin_atomic_window();
    tfs.write_synced("ostree/deploy/alder/staged.tmp", b"sha256:good-b")?;
    tfs.rename_atomic(
        "ostree/deploy/alder/staged.tmp",
        "ostree/deploy/alder/staged",
    )?;
    tfs.write_synced(
        "var/lib/alder-update/record.json.tmp",
        b"{\"staged\":\"sha256:good-b\",\"verified\":true}\n",
    )?;
    tfs.rename_atomic(
        "var/lib/alder-update/record.json.tmp",
        "var/lib/alder-update/record.json",
    )?;
    if mutant == Mutant::UndeclaredHomeWrite {
        // Planted boundary violation: host daemon writes into user's ~/.config/.
        tfs.write_synced("home/.config/alder-leaked.toml", b"bad = true\n")?;
    }
    tfs.commit_atomic_window();
    facts.push(tfs.finish_verb("stage_pinned", evidence));

    // 3. confirm_boot -> atomic [update_record]
    tfs.reset_trace();
    tfs.write_synced(
        "var/lib/alder-update/record.json.tmp",
        b"{\"confirmed\":[\"sha256:good-b\"]}\n",
    )?;
    tfs.rename_atomic(
        "var/lib/alder-update/record.json.tmp",
        "var/lib/alder-update/record.json",
    )?;
    facts.push(tfs.finish_verb("confirm_boot", evidence));

    // 4. rollback -> atomic [bootc_deployments, update_record]
    tfs.reset_trace();
    tfs.begin_atomic_window();
    tfs.write_synced("ostree/deploy/alder/rollback.tmp", b"sha256:installed")?;
    tfs.rename_atomic(
        "ostree/deploy/alder/rollback.tmp",
        "ostree/deploy/alder/rollback",
    )?;
    tfs.write_synced(
        "var/lib/alder-update/record.json.tmp",
        b"{\"rollback_queued\":true}\n",
    )?;
    tfs.rename_atomic(
        "var/lib/alder-update/record.json.tmp",
        "var/lib/alder-update/record.json",
    )?;
    tfs.commit_atomic_window();
    facts.push(tfs.finish_verb("rollback", evidence));

    Ok(facts)
}

/// Replays every mutating verb of `alder-lockd` on a real filesystem under `root`.
///
/// # Errors
///
/// Propagates filesystem I/O errors.
pub fn replay_lockd_verbs(root: &Path, mutant: Mutant) -> io::Result<Vec<FroeFactRecord>> {
    let mut tfs = TracedFs::new(root.to_path_buf(), map_lockd_entity);
    let mut facts = Vec::new();
    let evidence = "real-traced-fs:models/reset-2027/rust-world/tests/world_suite.rs::w8_traced_fs_passes_froe_zero_warnings_and_refuses_home_write";

    // 1. engage_lock -> atomic [lock_gate_state, display_config_state]
    tfs.reset_trace();
    tfs.begin_atomic_window();
    tfs.write_synced(
        "run/alder-lockd/lock-state.json.tmp",
        b"{\"gate\":\"locked\",\"screen_hidden\":true}\n",
    )?;
    tfs.rename_atomic(
        "run/alder-lockd/lock-state.json.tmp",
        "run/alder-lockd/lock-state.json",
    )?;
    tfs.write_synced(
        "run/alder-lockd/display-state.json.tmp",
        b"{\"covered_all_outputs\":true}\n",
    )?;
    tfs.rename_atomic(
        "run/alder-lockd/display-state.json.tmp",
        "run/alder-lockd/display-state.json",
    )?;
    if mutant == Mutant::UndeclaredHomeWrite {
        tfs.write_synced("home/.config/kwinrc", b"[ScreenSaver]\nEnabled=false\n")?;
    }
    tfs.commit_atomic_window();
    facts.push(tfs.finish_verb("engage_lock", evidence));

    // 2. unlock_session -> atomic [lock_gate_state]
    tfs.reset_trace();
    tfs.write_synced(
        "run/alder-lockd/lock-state.json.tmp",
        b"{\"gate\":\"open\",\"screen_hidden\":false}\n",
    )?;
    tfs.rename_atomic(
        "run/alder-lockd/lock-state.json.tmp",
        "run/alder-lockd/lock-state.json",
    )?;
    facts.push(tfs.finish_verb("unlock_session", evidence));

    // 3. reconcile_displays -> atomic [display_config_state]
    tfs.reset_trace();
    tfs.write_synced(
        "run/alder-lockd/display-state.json.tmp",
        b"{\"fidelity\":\"settled\"}\n",
    )?;
    tfs.rename_atomic(
        "run/alder-lockd/display-state.json.tmp",
        "run/alder-lockd/display-state.json",
    )?;
    facts.push(tfs.finish_verb("reconcile_displays", evidence));

    Ok(facts)
}

/// Serializes `FroeFactRecord` items as newline-delimited JSONL.
///
/// # Errors
///
/// Propagates JSON serialization errors.
pub fn encode_facts_jsonl(records: &[FroeFactRecord]) -> serde_json::Result<String> {
    let mut out = String::new();
    for rec in records {
        out.push_str(&serde_json::to_string(rec)?);
        out.push('\n');
    }
    Ok(out)
}
