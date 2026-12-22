//! Read only the checkout rooted at the displayed folder. No discovery above it,
//! no index refresh writes, no recursive submodule opens or external drivers.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path as LocalPath,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use alder_domain::Timestamp;
use alder_fileops::Path;
use alder_files_model::project::{Change, Changes, Checkout, GitStatus};
use gix::{
    Repository,
    bstr::ByteSlice,
    status::{self, Item},
};

const MAX_ENTRIES: usize = 20_000;
const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_COMMITS: usize = 1_024;
const BUDGET: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct Scan {
    start: Instant,
    interrupt: Arc<AtomicBool>,
}

impl Scan {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            interrupt: Arc::default(),
        }
    }

    pub fn cancel(&self) {
        self.interrupt.store(true, Ordering::Release);
    }

    pub fn expired(&self) -> bool {
        self.start.elapsed() >= BUDGET || self.interrupt.load(Ordering::Acquire)
    }

    fn changes(&self, repo: &Repository) -> Option<Changes> {
        if self.expired() {
            return None;
        }
        match repo.index_path().symlink_metadata() {
            Ok(meta) if meta.is_file() && meta.len() <= MAX_INDEX_BYTES => (),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            _ => return None,
        }
        let index = repo.index_or_empty().ok()?;
        if index.entries().len() > MAX_ENTRIES || self.expired() {
            return None;
        }
        let mut items = repo
            .status(gix::progress::Discard)
            .ok()?
            .index(gix::worktree::IndexPersistedOrInMemory::Persisted(index))
            .index_worktree_submodules(None)
            .tree_index_track_renames(status::tree_index::TrackRenames::Disabled)
            .index_worktree_rewrites(None)
            .untracked_files(status::UntrackedFiles::Files)
            .dirwalk_options(|o| {
                o.empty_patterns_match_prefix(false)
                    .emit_ignored(Some(gix::dir::walk::EmissionMode::Matching))
            })
            .should_interrupt_owned(self.interrupt.clone())
            .into_iter(Vec::new())
            .ok()?;
        let mut paths = BTreeMap::<String, Change>::new();
        for (count, item) in items.by_ref().enumerate() {
            if self.expired() || count >= MAX_ENTRIES {
                return None;
            }
            let item = item.ok()?;
            let Some(change) = classify(&item) else {
                continue;
            };
            let path = item.location().to_str().ok()?.to_owned();
            paths
                .entry(path)
                .and_modify(|prior| *prior = prior.followed_by(change))
                .or_insert(change);
        }
        // gix may report unreadable directories as a successful but incomplete
        // traversal. Inspect the outcome, never apply its index stat updates.
        let outcome = items.into_outcome()?.index_worktree;
        let walk = outcome.dirwalk?;
        let tracked = outcome.tracked_file_modification;
        if self.expired()
            || walk.read_dir_errors != 0
            || usize::try_from(walk.seen_entries).ok()? > MAX_ENTRIES
            || tracked.entries_processed != tracked.entries_to_process
        {
            return None;
        }
        Changes::collect(paths)
    }

    /// Only count complete histories and a single standard local tracking ref.
    /// Never resolve a URL, follow includes or relax the section filter for this.
    fn divergence(&self, repo: &Repository, branch: &str) -> Option<(usize, usize)> {
        if repo.is_shallow().ok()? {
            return None;
        }
        let config = repo.config_snapshot();
        let one = |key: String| {
            let values = config.plumbing().strings(key.as_str())?;
            let [value] = values.as_slice() else {
                return None;
            };
            Some(value.to_str().ok()?.to_owned())
        };
        let remote = one(format!("branch.{branch}.remote"))?;
        let merge = one(format!("branch.{branch}.merge"))?;
        let suffix = merge.strip_prefix("refs/heads/")?;
        if remote.is_empty()
            || !remote
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || one(format!("remote.{remote}.fetch"))?
                != format!("+refs/heads/*:refs/remotes/{remote}/*")
        {
            return None;
        }
        let name = gix::refs::FullName::try_from(format!("refs/remotes/{remote}/{suffix}")).ok()?;
        let upstream = repo.find_reference(name.as_ref()).ok()?.try_id()?.detach();
        let local = repo.head_id().ok()?.detach();
        if upstream == local {
            return Some((0, 0));
        }
        let history = |tip| {
            let mut seen = BTreeSet::new();
            let mut pending = vec![tip];
            while let Some(id) = pending.pop() {
                if self.expired() || seen.len() >= MAX_COMMITS {
                    return None;
                }
                if seen.insert(id) {
                    let commit = repo.find_commit(id).ok()?;
                    for parent in commit.decode().ok()?.parents() {
                        if pending.len() >= MAX_COMMITS {
                            return None;
                        }
                        pending.push(parent);
                    }
                }
            }
            Some(seen)
        };
        let left = history(local)?;
        let right = history(upstream)?;
        Some((
            left.difference(&right).count(),
            right.difference(&left).count(),
        ))
    }
}

impl GitStatus for Scan {
    fn checkout(&self, folder: &Path) -> Option<Checkout> {
        let path = folder.to_string();
        let path = LocalPath::new(&path);
        let marker = path.join(".git").symlink_metadata().ok()?;
        if !(marker.is_file() || marker.is_dir()) {
            return None;
        }
        // isolated excludes Git installation, user, system, environment and
        // includes. Reduced is enforced even for an owned folder. gix 0.91's
        // filter::extract_drivers and Cache::diff_drivers both use this filter.
        // Accept only our fixed API values: without core.symlinks gix's
        // filesystem_options() would create a probe link inside the checkout.
        let from_app = |m: &gix::config::file::Metadata| m.source == gix::config::Source::Api;
        let repo = gix::open::Options::isolated()
            .with_enforced_trust(gix::sec::Trust::Reduced)
            .filter_config_section(from_app)
            .config_overrides(["core.symlinks=true", "status.showUntrackedFiles=all"])
            .open(path)
            .ok()?;
        if repo.workdir()? != path
            || repo
                .config_snapshot()
                .plumbing()
                .boolean_filter("core.symlinks", from_app)
                .ok()?
                != Some(true)
        {
            return None;
        }
        let head = repo.head_name().ok()?;
        let branch = match &head {
            Some(name) => name.shorten().to_str().ok()?.to_owned(),
            None => format!("Detached {}", repo.head_id().ok()?.detach()),
        };
        let mut checkout = Checkout {
            branch,
            commit: None,
            changes: None,
            ahead_behind: None,
        };
        if let Some(changes) = self.changes(&repo) {
            let commit = repo
                .head_commit()
                .ok()
                .and_then(|c| c.time().ok())
                .and_then(|time| u64::try_from(time.seconds).ok())
                .map(|seconds| Timestamp::from_millis(seconds.saturating_mul(1000)));
            let counts = head.and_then(|_| self.divergence(&repo, &checkout.branch));
            if !self.expired() {
                checkout.changes = Some(changes);
                checkout.commit = commit;
                checkout.ahead_behind = counts;
            }
        }
        Some(checkout)
    }
}

fn classify(item: &Item) -> Option<Change> {
    use gix::diff::index::Change as Staged;
    use status::index_worktree::{Item::DirectoryContents, iter::Summary};
    match item {
        Item::TreeIndex(staged) => Some(match staged {
            Staged::Addition { .. } => Change::Added,
            Staged::Deletion { .. } => Change::Deleted,
            Staged::Modification { .. } | Staged::Rewrite { .. } => Change::Modified,
        }),
        Item::IndexWorktree(DirectoryContents { entry, .. })
            if matches!(entry.status, gix::dir::entry::Status::Ignored(_)) =>
        {
            Some(Change::Ignored)
        }
        Item::IndexWorktree(change) => Some(match change.summary()? {
            Summary::Conflict => Change::Conflict,
            Summary::Added => Change::Untracked,
            Summary::IntentToAdd | Summary::Copied => Change::Added,
            Summary::Removed => Change::Deleted,
            Summary::Modified | Summary::Renamed | Summary::TypeChange => Change::Modified,
        }),
    }
}

#[cfg(test)]
mod tests;
