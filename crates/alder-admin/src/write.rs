//! The write (AD2, AD4, AD5): check, compare, write beside, sync, rename, sync.

use crate::authority::{Granted, WriteFile};
use crate::tree::{Meta, Stat, Tree, TreeError};
use crate::{AdminError, EtcPath, Expected, Hash, MAX_BYTES, Refusal};

fn tree_error(e: TreeError) -> AdminError {
    match e {
        TreeError::Link => AdminError::Refused(Refusal::IsALink),
        TreeError::Failed => AdminError::Failed,
    }
}

/// What a write did, for the journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// The hash on disk before; `None` if the file was created.
    pub before: Option<Hash>,
    pub after: Hash,
}

/// Replaces or creates the file at `path` with `content`, if what is on disk is `expected`.
///
/// The order is the claims': look without following links (a link anywhere is `is-a-link`, a
/// non-file is `not-a-file`); compare the hash (`Changed`, nothing written); write a temporary
/// file beside the target with the target's owner, group, mode and label (`root:root`, `0644` for a
/// new file); sync it; rename it over the target; sync the folder. Cut anywhere, the target holds
/// the old bytes or the new ones. At most one folder is created, and only for a new file.
pub fn write_file<T: Tree>(
    tree: &mut T,
    grant: &Granted<WriteFile>,
    path: &EtcPath,
    expected: &Expected,
    content: &[u8],
) -> Result<Written, AdminError> {
    if content.len() > MAX_BYTES {
        return Err(AdminError::Refused(Refusal::TooLarge));
    }
    let stat = tree.stat(grant, path).map_err(tree_error)?;
    let (meta, before) = match (&stat, expected) {
        (Stat::NotAFile, _) => return Err(AdminError::Refused(Refusal::NotAFile)),
        (Stat::Missing { missing_folders }, Expected::Absent) => {
            match missing_folders {
                0 => {}
                1 => {
                    tree.make_folder(grant, path).map_err(tree_error)?;
                }
                _ => return Err(AdminError::Refused(Refusal::BadPath)),
            }
            (Meta::created(), None)
        }
        (Stat::Missing { .. }, Expected::Hash(_)) | (Stat::File(_), Expected::Absent) => {
            return Err(AdminError::Changed);
        }
        (Stat::File(meta), Expected::Hash(want)) => {
            let bytes = tree.read(grant, path, MAX_BYTES).map_err(tree_error)?;
            if bytes.len() > MAX_BYTES {
                return Err(AdminError::Refused(Refusal::TooLarge));
            }
            let have = Hash::of(&bytes);
            if &have != want {
                return Err(AdminError::Changed);
            }
            (meta.clone(), Some(have))
        }
    };
    let temp = tree.create_temp(grant, path, &meta).map_err(tree_error)?;
    let renamed = (|| {
        tree.write_temp(grant, temp, content)?;
        tree.sync_temp(grant, temp)?;
        tree.rename_temp(grant, temp, path)
    })();
    if let Err(e) = renamed {
        // Best effort: the file is as it was; a temporary file may be left if this fails too.
        tree.discard_temp(grant, temp).unwrap_or_default();
        return Err(tree_error(e));
    }
    // The new bytes are in place; whether the folder entry is durable is the last word, and a
    // failure here does not make the write not have happened.
    tree.sync_folder(grant, path).unwrap_or_default();
    Ok(Written {
        before,
        after: Hash::of(content),
    })
}
