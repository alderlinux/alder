//! A listing: what a walk of a tree found, as plain data. The planners read two of them and never
//! touch a filesystem. Paths are relative to the tree's root (`/` is Home, or a backup's `Home/`).

use std::collections::BTreeMap;
use std::fmt;

use alder_fileops::{Mtime, Path, PathError, Size};

use crate::manifest::FileStamp;

/// What a listed entry is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeKind {
    File,
    Folder,
    /// A symbolic link and its target text. Never followed.
    Link(String),
    /// A socket, pipe or device: left out of a backup, with a mention in the outcome.
    Special,
}

/// One entry of a listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub path: Path,
    pub kind: NodeKind,
    pub size: Size,
    pub mtime: Mtime,
    /// Status-change timestamp of the source file (nanoseconds since UNIX epoch), when known (FH2).
    pub ctime: Option<u64>,
    /// Filesystem inode number of the source file, when known (FH2).
    pub inode: Option<u64>,
    /// Permission bits (`0o755`).
    pub mode: u32,
    /// A folder that holds a valid `CACHEDIR.TAG`.
    pub cache_tag: bool,
}

impl Node {
    pub fn new(path: Path, kind: NodeKind, size: u64, mtime: u64, mode: u32) -> Self {
        Self {
            path,
            kind,
            size: Size::new(size),
            mtime: Mtime::new(mtime),
            ctime: None,
            inode: None,
            mode,
            cache_tag: false,
        }
    }

    /// Attaches source-file `(ctime, inode)` identity for sound hard-link deduplication (FH2).
    #[must_use]
    pub fn with_identity(mut self, ctime: Option<u64>, inode: Option<u64>) -> Self {
        self.ctime = ctime;
        self.inode = inode;
        self
    }
}

/// Why an entry was refused when a listing was made from untrusted names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsafe {
    pub path: String,
    pub why: PathError,
}

impl fmt::Display for Unsafe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a path inside Home: {}", self.path, self.why)
    }
}

impl std::error::Error for Unsafe {}

/// Entries in path order, each path once, the root not among them. Parents sort before their
/// children, so a walk in order makes a folder before what is in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing(Vec<Node>);

impl Listing {
    pub fn new(mut nodes: Vec<Node>) -> Self {
        nodes.retain(|n| !n.path.is_root());
        nodes.sort_by(|a, b| a.path.cmp(&b.path));
        nodes.dedup_by(|b, a| a.path == b.path);
        Self(nodes)
    }

    /// From names as a walker read them. An absolute-looking, `..`, empty or otherwise unsafe path
    /// refuses the whole listing (HB5): an entry must not land outside Home.
    pub fn from_raw(raw: Vec<(String, Node)>) -> Result<Self, Unsafe> {
        let mut nodes = Vec::new();
        for (text, mut node) in raw {
            let rooted = format!("/{text}");
            let parsed = if text.is_empty() {
                Err(PathError::Empty)
            } else if text.starts_with('/') {
                Err(PathError::NotAbsolute)
            } else {
                Path::parse(&rooted)
            };
            node.path = parsed.map_err(|why| Unsafe {
                path: text.clone(),
                why,
            })?;
            nodes.push(node);
        }
        Ok(Self::new(nodes))
    }

    pub fn nodes(&self) -> &[Node] {
        &self.0
    }

    pub fn get(&self, path: &Path) -> Option<&Node> {
        self.0
            .binary_search_by(|n| n.path.cmp(path))
            .ok()
            .and_then(|i| self.0.get(i))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Replaces each file's `(ctime, inode)` with the source stamps recorded in a backup manifest
    /// (FH2). Files missing from `stamps` (including older v1 manifests) get `None` so deduplication
    /// falls back to copying rather than comparing backup-drive inodes against Home.
    #[must_use]
    pub fn with_stamps(mut self, stamps: &BTreeMap<Path, FileStamp>) -> Self {
        for node in &mut self.0 {
            if node.kind == NodeKind::File
                && let Some(stamp) = stamps.get(&node.path)
            {
                node.ctime = stamp.ctime;
                node.inode = stamp.inode;
            } else {
                node.ctime = None;
                node.inode = None;
            }
        }
        self
    }
}
