//! Naming: the name "Keep both" chooses.

use alloc::vec::Vec;

use crate::types::Name;

/// Appends the decimal digits of `n`.
fn push_number(out: &mut Vec<u8>, n: u32) {
    let mut digits = [0u8; 10];
    let mut len = 0usize;
    let mut rest = n;
    loop {
        let digit = u8::try_from(rest.checked_rem(10).unwrap_or(0)).unwrap_or(0);
        if let Some(slot) = digits.get_mut(len) {
            *slot = b'0'.saturating_add(digit);
        }
        len = len.saturating_add(1);
        rest = rest.checked_div(10).unwrap_or(0);
        if rest == 0 || len >= digits.len() {
            break;
        }
    }
    while len > 0 {
        len = len.saturating_sub(1);
        if let Some(d) = digits.get(len) {
            out.push(*d);
        }
    }
}

/// Where the extension starts in a file name: the last `.` that is neither first nor last.
fn extension_start(name: &[u8]) -> Option<usize> {
    let last = name.len().checked_sub(1)?;
    let mut i = last;
    while i > 0 {
        if name.get(i) == Some(&b'.') {
            return if i == last { None } else { Some(i) };
        }
        i = i.saturating_sub(1);
    }
    None
}

fn candidate(name: &[u8], is_folder: bool, n: u32) -> Name {
    let split = if is_folder {
        None
    } else {
        extension_start(name)
    };
    let (stem, ext) = match split {
        Some(i) => (name.get(..i).unwrap_or(name), name.get(i..).unwrap_or(&[])),
        None => (name, &[][..]),
    };
    let mut out = Vec::with_capacity(name.len().saturating_add(8));
    out.extend_from_slice(stem);
    out.extend_from_slice(b" (");
    push_number(&mut out, n);
    out.push(b')');
    out.extend_from_slice(ext);
    Name(out)
}

/// The first of `name (2)`, `name (3)`, ... (before the extension of a file) that is not in
/// `taken`. Deterministic: the same inputs give the same name. `None` only if a `u32` counter
/// ran out, which `taken` would need four billion names to cause.
pub fn fresh_name(name: &Name, is_folder: bool, taken: &[&Name]) -> Option<Name> {
    let mut n: u32 = 2;
    loop {
        let c = candidate(&name.0, is_folder, n);
        if !taken.iter().any(|t| **t == c) {
            return Some(c);
        }
        n = n.checked_add(1)?;
    }
}
