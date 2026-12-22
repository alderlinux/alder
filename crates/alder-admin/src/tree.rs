//! The tree the write runs over: a port with the effects the real one has (`openat2` and friends)
//! and an in-memory one that can be cut after any effect (AD2, AD4, AD5).

use std::collections::BTreeMap;

use crate::EtcPath;
use crate::authority::{Granted, WriteFile};

/// Owner, group, mode and security label of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub uid: u32,
    pub gid: u32,
    pub mode: u32,
    /// The SELinux label, as the bytes of `security.selinux`, if the file has one.
    pub label: Option<Vec<u8>>,
}

impl Meta {
    /// What a file the helper creates gets: `root:root`, `0644`, the folder's label by default.
    pub fn created() -> Meta {
        Meta {
            uid: 0,
            gid: 0,
            mode: 0o644,
            label: None,
        }
    }
}

/// What is at a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stat {
    /// Nothing; `missing_folders` of the folders on the way are missing too.
    Missing {
        missing_folders: usize,
    },
    File(Meta),
    /// A folder, a socket, a device, a pipe: anything but a regular file.
    NotAFile,
}

/// Why an effect failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeError {
    /// A symbolic link was met, in a folder on the way or at the file.
    Link,
    Failed,
}

/// A temporary file the helper made beside its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TempId(pub u64);

/// The effects of a write. Every one takes the token that only a polkit yes makes (AD3), and none
/// follows a link (AD2): meeting one is [`TreeError::Link`]. There is no delete of anything but
/// the helper's own temporary file, no rename of anything else, and no read of more than asked.
pub trait Tree {
    /// Looks at the file without following links, folders on the way included.
    fn stat(&mut self, grant: &Granted<WriteFile>, path: &EtcPath) -> Result<Stat, TreeError>;
    /// At most `max + 1` bytes of the file.
    fn read(
        &mut self,
        grant: &Granted<WriteFile>,
        path: &EtcPath,
        max: usize,
    ) -> Result<Vec<u8>, TreeError>;
    /// Makes the one missing folder that holds `path` (`root:root`, `0755`).
    fn make_folder(&mut self, grant: &Granted<WriteFile>, path: &EtcPath) -> Result<(), TreeError>;
    /// A new empty temporary file beside `path` with `meta` already applied.
    fn create_temp(
        &mut self,
        grant: &Granted<WriteFile>,
        path: &EtcPath,
        meta: &Meta,
    ) -> Result<TempId, TreeError>;
    fn write_temp(
        &mut self,
        grant: &Granted<WriteFile>,
        temp: TempId,
        bytes: &[u8],
    ) -> Result<(), TreeError>;
    /// Makes the temporary file's data durable.
    fn sync_temp(&mut self, grant: &Granted<WriteFile>, temp: TempId) -> Result<(), TreeError>;
    /// Atomically replaces (or creates) `path` with the temporary file.
    fn rename_temp(
        &mut self,
        grant: &Granted<WriteFile>,
        temp: TempId,
        path: &EtcPath,
    ) -> Result<(), TreeError>;
    /// Makes the folder's entries durable.
    fn sync_folder(&mut self, grant: &Granted<WriteFile>, path: &EtcPath) -> Result<(), TreeError>;
    /// Removes a temporary file this helper made. Nothing else can be removed.
    fn discard_temp(&mut self, grant: &Granted<WriteFile>, temp: TempId) -> Result<(), TreeError>;
}

/// One thing in a [`MemTree`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Folder,
    File {
        bytes: Vec<u8>,
        meta: Meta,
        /// Data that was synced before the rename survives a crash; other data may not.
        durable: bool,
    },
    Link(String),
    /// A device, a socket, a pipe.
    Special,
}

#[derive(Clone, Debug)]
struct Temp {
    folder: Vec<String>,
    meta: Meta,
    bytes: Vec<u8>,
    durable: bool,
}

/// An in-memory tree below `/etc`. `cut_after(n)` makes every call after the n-th fail without
/// changing anything: the process was killed there.
#[derive(Clone, Debug, Default)]
pub struct MemTree {
    nodes: BTreeMap<Vec<String>, Node>,
    temps: BTreeMap<u64, Temp>,
    next: u64,
    calls: usize,
    cut: Option<usize>,
}

fn key(path: &EtcPath) -> Vec<String> {
    path.components().to_vec()
}

impl MemTree {
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts a node at `path` (`/etc/hosts` is `["hosts"]`), as a test arranges its world.
    pub fn insert(&mut self, path: &[&str], node: Node) {
        self.nodes
            .insert(path.iter().map(|s| (*s).to_owned()).collect(), node);
    }

    pub fn file(&mut self, path: &[&str], bytes: &[u8], meta: Meta) {
        self.insert(
            path,
            Node::File {
                bytes: bytes.to_vec(),
                meta,
                durable: true,
            },
        );
    }

    pub fn node(&self, path: &[&str]) -> Option<&Node> {
        let k: Vec<String> = path.iter().map(|s| (*s).to_owned()).collect();
        self.nodes.get(&k)
    }

    /// Every path now in the tree, with what is there.
    pub fn nodes(&self) -> &BTreeMap<Vec<String>, Node> {
        &self.nodes
    }

    /// How many calls have been made.
    pub fn calls(&self) -> usize {
        self.calls
    }

    pub fn cut_after(&mut self, calls: usize) {
        self.cut = Some(calls);
    }

    pub fn temp_files(&self) -> usize {
        self.temps.len()
    }

    /// What the tree would hold after a crash now: a file whose data was not synced is empty.
    pub fn after_crash(&self) -> BTreeMap<Vec<String>, Node> {
        self.nodes
            .iter()
            .map(|(k, n)| {
                let n = match n {
                    Node::File {
                        meta,
                        durable: false,
                        ..
                    } => Node::File {
                        bytes: Vec::new(),
                        meta: meta.clone(),
                        durable: true,
                    },
                    other @ (Node::Folder
                    | Node::File { durable: true, .. }
                    | Node::Link(_)
                    | Node::Special) => other.clone(),
                };
                (k.clone(), n)
            })
            .collect()
    }

    fn step(&mut self) -> Result<(), TreeError> {
        if self.cut.is_some_and(|n| self.calls >= n) {
            return Err(TreeError::Failed);
        }
        self.calls = self.calls.saturating_add(1);
        Ok(())
    }

    /// Walks the folders above `path`; a link on the way is [`TreeError::Link`].
    /// Returns how many of them are missing, or `Err(NotAFile)` as `Ok(None)`.
    fn folders(&self, path: &[String]) -> Result<Option<usize>, TreeError> {
        let Some((_, folders)) = path.split_last() else {
            return Err(TreeError::Failed);
        };
        let mut missing = 0usize;
        for i in 0..folders.len() {
            let prefix = folders.get(..=i).unwrap_or(&[]).to_vec();
            match self.nodes.get(&prefix) {
                Some(Node::Link(_)) => return Err(TreeError::Link),
                Some(Node::Folder) if missing == 0 => {}
                Some(Node::Folder) => return Err(TreeError::Failed),
                Some(_) => return Ok(None),
                None => missing = missing.saturating_add(1),
            }
        }
        Ok(Some(missing))
    }
}

impl Tree for MemTree {
    fn stat(&mut self, _g: &Granted<WriteFile>, path: &EtcPath) -> Result<Stat, TreeError> {
        self.step()?;
        let k = key(path);
        let Some(missing) = self.folders(&k)? else {
            return Ok(Stat::NotAFile);
        };
        if missing > 0 {
            return Ok(Stat::Missing {
                missing_folders: missing,
            });
        }
        match self.nodes.get(&k) {
            None => Ok(Stat::Missing { missing_folders: 0 }),
            Some(Node::Link(_)) => Err(TreeError::Link),
            Some(Node::File { meta, .. }) => Ok(Stat::File(meta.clone())),
            Some(Node::Folder | Node::Special) => Ok(Stat::NotAFile),
        }
    }

    fn read(
        &mut self,
        _g: &Granted<WriteFile>,
        path: &EtcPath,
        max: usize,
    ) -> Result<Vec<u8>, TreeError> {
        self.step()?;
        let k = key(path);
        if self.folders(&k)? != Some(0) {
            return Err(TreeError::Failed);
        }
        match self.nodes.get(&k) {
            Some(Node::File { bytes, .. }) => {
                Ok(bytes.iter().copied().take(max.saturating_add(1)).collect())
            }
            Some(Node::Link(_)) => Err(TreeError::Link),
            _ => Err(TreeError::Failed),
        }
    }

    fn make_folder(&mut self, _g: &Granted<WriteFile>, path: &EtcPath) -> Result<(), TreeError> {
        self.step()?;
        let k = key(path);
        if self.folders(&k)? != Some(1) {
            return Err(TreeError::Failed);
        }
        let folder: Vec<String> = k.split_last().map(|(_, f)| f.to_vec()).unwrap_or_default();
        self.nodes.insert(folder, Node::Folder);
        Ok(())
    }

    fn create_temp(
        &mut self,
        _g: &Granted<WriteFile>,
        path: &EtcPath,
        meta: &Meta,
    ) -> Result<TempId, TreeError> {
        self.step()?;
        let k = key(path);
        if self.folders(&k)? != Some(0) {
            return Err(TreeError::Failed);
        }
        let folder = k.split_last().map(|(_, f)| f.to_vec()).unwrap_or_default();
        self.next = self.next.saturating_add(1);
        self.temps.insert(
            self.next,
            Temp {
                folder,
                meta: meta.clone(),
                bytes: Vec::new(),
                durable: false,
            },
        );
        Ok(TempId(self.next))
    }

    fn write_temp(
        &mut self,
        _g: &Granted<WriteFile>,
        temp: TempId,
        bytes: &[u8],
    ) -> Result<(), TreeError> {
        self.step()?;
        let t = self.temps.get_mut(&temp.0).ok_or(TreeError::Failed)?;
        t.bytes.extend_from_slice(bytes);
        t.durable = false;
        Ok(())
    }

    fn sync_temp(&mut self, _g: &Granted<WriteFile>, temp: TempId) -> Result<(), TreeError> {
        self.step()?;
        self.temps
            .get_mut(&temp.0)
            .ok_or(TreeError::Failed)?
            .durable = true;
        Ok(())
    }

    fn rename_temp(
        &mut self,
        _g: &Granted<WriteFile>,
        temp: TempId,
        path: &EtcPath,
    ) -> Result<(), TreeError> {
        self.step()?;
        let k = key(path);
        if self.folders(&k)? != Some(0) {
            return Err(TreeError::Failed);
        }
        if matches!(self.nodes.get(&k), Some(Node::Link(_))) {
            return Err(TreeError::Link);
        }
        let t = self.temps.remove(&temp.0).ok_or(TreeError::Failed)?;
        if k.split_last().map(|(_, f)| f) != Some(t.folder.as_slice()) {
            return Err(TreeError::Failed);
        }
        self.nodes.insert(
            k,
            Node::File {
                bytes: t.bytes,
                meta: t.meta,
                durable: t.durable,
            },
        );
        Ok(())
    }

    fn sync_folder(&mut self, _g: &Granted<WriteFile>, _path: &EtcPath) -> Result<(), TreeError> {
        // The entry is durable now; the file's data was made durable (or not) by `sync_temp`.
        self.step()
    }

    fn discard_temp(&mut self, _g: &Granted<WriteFile>, temp: TempId) -> Result<(), TreeError> {
        self.step()?;
        self.temps
            .remove(&temp.0)
            .map(|_t| ())
            .ok_or(TreeError::Failed)
    }
}
