//! `Tree::copy` on `MemFs`: staged, chunked, one effect per step, so a cut after any effect can
//! be tested (#1163).
//!
//! The effects of a copy, in order: create the staged file; append each chunk (at most
//! [`COPY_CHUNK`] bytes); set the times; sync; rename over the destination.

use super::{Content, EntryKind, MemFs, Meta, Node};
use crate::{COPY_CHUNK, Change, FsError, Name, Path, RenameMode, Size, Stamp, Tree};

/// How many staged names to try before giving up (leftovers of earlier cuts).
const STAGE_ATTEMPTS: u32 = 16;

impl Content {
    /// `n` bytes from `offset`, as a content of their own (at most one chunk).
    fn slice(&self, offset: u64, n: u64) -> Content {
        match self {
            Content::Data(d) => {
                let start = usize::try_from(offset).unwrap_or(usize::MAX);
                let end = usize::try_from(offset.saturating_add(n)).unwrap_or(usize::MAX);
                Content::Data(d.get(start..end.min(d.len())).unwrap_or_default().to_vec())
            }
            Content::Sparse { fill, .. } => Content::Sparse {
                len: n,
                fill: *fill,
            },
        }
    }

    /// Appends a chunk.
    fn append(&mut self, chunk: Content) {
        match (&mut *self, chunk) {
            (Content::Data(a), Content::Data(b)) => a.extend(b),
            (Content::Sparse { len, fill }, Content::Sparse { len: more, fill: f })
                if *fill == f =>
            {
                *len = len.saturating_add(more);
            }
            (Content::Data(a), chunk) if a.is_empty() => *self = chunk,
            (_, chunk) => {
                let mut bytes = self.bytes().collect::<Vec<u8>>();
                bytes.extend(chunk.bytes());
                *self = Content::Data(bytes);
            }
        }
    }
}

impl MemFs {
    /// The most bytes any [`Tree::copy`] on this filesystem held at once: never more than
    /// [`COPY_CHUNK`], however large the file. The memory bound of #1163, stated as a counter.
    pub fn largest_copy_chunk(&self) -> u64 {
        self.largest_chunk
    }

    /// The target text of the link at `path`; `None` if it is not a link.
    pub fn link_target(&self, path: &Path) -> Option<String> {
        let node = self.nodes.get(path).filter(|n| n.kind == EntryKind::Link)?;
        Some(String::from_utf8_lossy(&node.content.to_vec().ok()?).into_owned())
    }

    /// Removes a staged file after a failure other than a cut (nothing is announced twice).
    fn drop_stage(&mut self, stage: &Path, error: FsError) -> FsError {
        if error != FsError::Interrupted {
            self.remove_stage(stage);
        }
        error
    }

    /// A cancellation asked for by the caller: unlike a cut, it cleans up.
    fn cancelled(&mut self, stage: &Path) -> FsError {
        self.remove_stage(stage);
        FsError::Interrupted
    }

    fn remove_stage(&mut self, stage: &Path) {
        if self.nodes.remove(stage).is_some() {
            self.unsynced.remove(stage);
            self.volatile.remove(stage);
            self.announce(Change::Gone {
                path: stage.clone(),
            });
        }
    }

    pub(super) fn copy_streaming(
        &mut self,
        from: &Path,
        to: &Path,
        replace: bool,
        progress: &mut dyn FnMut(Size) -> bool,
    ) -> Result<Stamp, FsError> {
        self.guard(from)?;
        self.guard(to)?;
        if from.is_root() || to.is_root() {
            return Err(FsError::IsRoot);
        }
        let source = self.node(from)?;
        if source.kind == EntryKind::Folder {
            return Err(FsError::NotAFile(from.clone()));
        }
        let (kind, total, mtime, mode) = (
            source.kind,
            source.content.len(),
            source.mtime,
            source.meta.mode,
        );
        let (group, mime) = (source.meta.group.clone(), source.meta.mime.clone());
        self.check_parent(to)?;
        if from == to {
            return Err(FsError::Exists(to.clone()));
        }
        match self.nodes.get(to) {
            None => {}
            Some(_) if !replace => return Err(FsError::Exists(to.clone())),
            Some(n) if n.kind == EntryKind::Folder => return Err(FsError::NotAFile(to.clone())),
            Some(_) => {}
        }
        if let Some(vol) = self.volume_rec(to)
            && self.volume_view(vol).free < total
        {
            return Err(FsError::NoSpace(to.clone()));
        }
        let (Some(parent), Some(name)) = (to.parent(), to.name()) else {
            return Err(FsError::IsRoot);
        };
        let stage = (0..STAGE_ATTEMPTS)
            .filter_map(|n| Name::new(&format!(".{name}.alder-copy-{n}")).ok())
            .map(|n| parent.join(&n))
            .find(|p| !self.nodes.contains_key(p))
            .ok_or_else(|| FsError::Exists(to.clone()))?;

        // 1. The staged file, empty, with the source's mode.
        self.begin_effect()?;
        let id = self.fresh_id()?;
        let mut meta = Meta::new(kind, self.clock);
        meta.mode = mode;
        meta.group = group;
        meta.mime = mime;
        let node = Node {
            id,
            kind,
            content: Content::Data(Vec::new()),
            mtime: self.clock,
            meta,
        };
        let stamp = node.stamp(false);
        self.nodes.insert(stage.clone(), node);
        self.note_unsynced(&stage);
        self.note_volatile(&stage);
        self.announce(Change::Appeared {
            path: stage.clone(),
            stamp,
        });

        // 2. The bytes, one chunk at a time.
        let mut offset = 0u64;
        while offset < total.bytes() {
            let n = COPY_CHUNK.min(total.bytes().saturating_sub(offset));
            if let Err(e) = self.begin_effect() {
                return Err(self.drop_stage(&stage, e));
            }
            let Some(chunk) = self.nodes.get(from).map(|s| s.content.slice(offset, n)) else {
                return Err(self.drop_stage(&stage, FsError::NotFound(from.clone())));
            };
            self.largest_chunk = self.largest_chunk.max(n);
            if let Some(node) = self.nodes.get_mut(&stage) {
                node.content.append(chunk);
                node.mtime = self.clock;
            }
            offset = offset.saturating_add(n);
            if !progress(Size::new(offset)) {
                return Err(self.cancelled(&stage));
            }
        }
        if total.bytes() == 0 && !progress(Size::new(0)) {
            return Err(self.cancelled(&stage));
        }

        // 3. The times, 4. durability, 5. the name.
        if let Err(e) = self.begin_effect() {
            return Err(self.drop_stage(&stage, e));
        }
        if let Some(node) = self.nodes.get_mut(&stage) {
            node.mtime = mtime;
        }
        if let Err(e) = self.sync(&stage) {
            return Err(self.drop_stage(&stage, e));
        }
        let how = if replace {
            RenameMode::ReplaceFile
        } else {
            RenameMode::NoReplace
        };
        self.rename(&stage, to, how)
            .map_err(|e| self.drop_stage(&stage, e))
    }
}
