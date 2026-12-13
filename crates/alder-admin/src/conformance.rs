//! What every [`Admin`] does, whether it is the fake or the client of the real service over the
//! bus. The caller arranges that `read` shows what is in `/etc/alder-conformance/` afterwards.

use crate::{Admin, AdminError, Hash, Refusal};

/// `read(name)` is the bytes of `/etc/alder-conformance/<name>`, `None` if it is not there.
pub fn admin<A: Admin>(
    admin: &mut A,
    mut read: impl FnMut(&str) -> Option<Vec<u8>>,
) -> Result<(), String> {
    let path = "/etc/alder-conformance/a.conf";
    let one = admin
        .write_file(path, "", b"one")
        .map_err(|e| format!("create: {e}"))?;
    if one != Hash::of(b"one").as_str() {
        return Err("create returned the wrong hash".to_owned());
    }
    if read("a.conf").as_deref() != Some(b"one".as_slice()) {
        return Err("create did not write".to_owned());
    }
    if admin.write_file(path, "", b"x") != Err(AdminError::Changed) {
        return Err("creating over an existing file was not Changed".to_owned());
    }
    let stale = Hash::of(b"other");
    if admin.write_file(path, stale.as_str(), b"x") != Err(AdminError::Changed) {
        return Err("a stale hash was not Changed".to_owned());
    }
    if read("a.conf").as_deref() != Some(b"one".as_slice()) {
        return Err("a refused write changed the file".to_owned());
    }
    let two = admin
        .write_file(path, &one, b"two")
        .map_err(|e| format!("replace: {e}"))?;
    if two != Hash::of(b"two").as_str() || read("a.conf").as_deref() != Some(b"two".as_slice()) {
        return Err("replace did not write".to_owned());
    }
    if admin.write_file("/usr/lib/x", "", b"x") != Err(AdminError::Refused(Refusal::OutsideEtc)) {
        return Err("a path outside /etc was not refused".to_owned());
    }
    if admin.write_file("/etc/../usr/x", "", b"x") != Err(AdminError::Refused(Refusal::BadPath)) {
        return Err("a path with .. was not refused".to_owned());
    }
    Ok(())
}
