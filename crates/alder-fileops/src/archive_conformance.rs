//! The suite every [`Codec`] passes (#738): [`MemCodec`](crate::MemCodec) in this crate's tests,
//! the zip, tar.gz and tar.zst codec of `alder-archive` on real bytes. It checks what
//! [`crate::archive`] promises of reading and writing, for every [`Format`].

use crate::archive::{ArchiveError, BOUND, Codec, Format, Member, MemberKind};

const FORMATS: [Format; 3] = [Format::Zip, Format::TarGz, Format::TarZst];

fn same(a: &Member, b: &Member) -> bool {
    a.path.trim_end_matches('/') == b.path.trim_end_matches('/')
        && a.kind == b.kind
        && a.data == b.data
}

/// Runs every check on `codec`; the first failure is the error.
pub fn archive<C: Codec>(codec: &C) -> Result<(), String> {
    let members = vec![
        Member::folder("docs"),
        Member::file("docs/a.txt", b"alpha"),
        Member::file("docs/b.bin", &[0, 1, 2, 255]),
        Member::file("empty", b""),
        Member::file("big.txt", &vec![b'x'; 200_000]),
    ];
    for format in FORMATS {
        let bytes = codec
            .pack(format, &members)
            .map_err(|e| format!("{format:?}: pack: {e}"))?;
        let back = codec
            .unpack(format, &bytes)
            .map_err(|e| format!("{format:?}: unpack: {e}"))?;
        if back.len() != members.len() || !members.iter().zip(&back).all(|(a, b)| same(a, b)) {
            return Err(format!(
                "{format:?}: the members do not come back as they went in"
            ));
        }
        // Not an archive.
        if codec
            .unpack(format, b"this is not an archive at all")
            .is_ok()
        {
            return Err(format!("{format:?}: text was read as an archive"));
        }
        // Cut short: damaged, or at least not read as whole.
        let cut = bytes.get(..bytes.len().saturating_div(2)).unwrap_or(&[]);
        match codec.unpack(format, cut) {
            Err(ArchiveError::Damaged | ArchiveError::NotAnArchive) => {}
            other => return Err(format!("{format:?}: a cut archive read as {other:?}")),
        }
        // A link is not something this codec makes.
        if codec.pack(format, &[Member::link("l")]).is_ok() {
            return Err(format!("{format:?}: a link was packed"));
        }
    }
    // One format's bytes are not another's.
    let zip = codec
        .pack(Format::Zip, &members)
        .map_err(|e| format!("pack: {e}"))?;
    if codec.unpack(Format::TarGz, &zip).is_ok() {
        return Err("a zip was read as a tar.gz".to_owned());
    }
    let empty = codec
        .pack(Format::TarGz, &[])
        .map_err(|e| format!("empty: {e}"))?;
    match codec.unpack(Format::TarGz, &empty) {
        Ok(v) if v.is_empty() => {}
        other => return Err(format!("an empty archive read as {other:?}")),
    }
    let _ = (BOUND, MemberKind::File);
    Ok(())
}
