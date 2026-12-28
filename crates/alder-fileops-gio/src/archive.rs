//! The real side of `alder-fileops`' [`Codec`]: zip, tar.gz and tar.zst, read and written in
//! memory (#738).
//!
//! # What it promises
//!
//! - **A bound.** Every read stops at [`BOUND`] bytes of unpacked content ([`ArchiveError::TooLarge`]):
//!   the reader is capped as it decompresses, so a decompression bomb is stopped, not allocated.
//! - **Paths as written.** A member's path is returned exactly as the archive has it, `..`
//!   and absolute paths included; deciding what may be written is [`alder_fileops::archive::confine`]'s
//!   (F11), not this crate's. Nothing here touches the disk.
//! - **Links and special files** are returned as [`MemberKind::Link`] (symlinks, hard links)
//!   or skipped (devices, FIFOs); they are never written by the job.
//! - **Encrypted zip members** are returned with `needs_password` and no data. Making an
//!   encrypted archive, and reading AES ones, is not supported ([`ArchiveError::Unsupported`]).
//!
//! # Named assumptions
//!
//! 1. The `zip`, `tar`, `flate2` and `zstd` crates read the formats as their specifications say.
//! 2. A zip entry's modification time is taken as written, without a timezone.

use std::io::{Cursor, Read, Write};

use alder_fileops::Mtime;
use alder_fileops::archive::{ArchiveError, BOUND, Codec, Format, Member, MemberKind};

/// The codec for every [`Format`].
#[derive(Clone, Copy, Debug, Default)]
pub struct RealCodec;

impl Codec for RealCodec {
    fn unpack(&self, format: Format, bytes: &[u8]) -> Result<Vec<Member>, ArchiveError> {
        match format {
            Format::Zip => unpack_zip(bytes),
            Format::TarGz => unpack_tar(flate2::read::GzDecoder::new(bytes)),
            Format::TarZst => {
                let decoder = zstd::stream::read::Decoder::new(bytes)
                    .map_err(|_e| ArchiveError::NotAnArchive)?;
                unpack_tar(decoder)
            }
        }
    }

    fn pack(&self, format: Format, members: &[Member]) -> Result<Vec<u8>, ArchiveError> {
        if members.iter().any(|m| m.kind == MemberKind::Link) {
            return Err(ArchiveError::Unsupported);
        }
        match format {
            Format::Zip => pack_zip(members),
            Format::TarGz => {
                let mut encoder =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                pack_tar(&mut encoder, members)?;
                encoder.finish().map_err(|_e| ArchiveError::Damaged)
            }
            Format::TarZst => {
                let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 3)
                    .map_err(|_e| ArchiveError::Damaged)?;
                pack_tar(&mut encoder, members)?;
                encoder.finish().map_err(|_e| ArchiveError::Damaged)
            }
        }
    }
}

/// Reads at most what is left of the bound; one byte more than it is `TooLarge`.
fn read_bounded<R: Read>(reader: R, left: &mut u64) -> Result<Vec<u8>, ArchiveError> {
    let mut data = Vec::new();
    let got = reader
        .take(left.saturating_add(1))
        .read_to_end(&mut data)
        .map_err(|_e| ArchiveError::Damaged)?;
    let got = u64::try_from(got).unwrap_or(u64::MAX);
    if got > *left {
        return Err(ArchiveError::TooLarge);
    }
    *left = left.saturating_sub(got);
    Ok(data)
}

fn mtime(seconds: u64) -> Mtime {
    Mtime::new(seconds.saturating_mul(1000))
}

fn unpack_zip(bytes: &[u8]) -> Result<Vec<Member>, ArchiveError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| match e {
        zip::result::ZipError::InvalidArchive(_) | zip::result::ZipError::Io(_) => {
            // A cut archive lacks its central directory: damaged if it begins like a zip.
            if bytes.starts_with(b"PK") {
                ArchiveError::Damaged
            } else {
                ArchiveError::NotAnArchive
            }
        }
        zip::result::ZipError::UnsupportedArchive(_) => ArchiveError::Unsupported,
        _ => ArchiveError::NotAnArchive,
    })?;
    let mut left = BOUND;
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let (path, is_dir, symlink, encrypted) = {
            let raw = archive
                .by_index_raw(index)
                .map_err(|_e| ArchiveError::Damaged)?;
            (
                String::from_utf8_lossy(raw.name_raw()).into_owned(),
                raw.is_dir(),
                raw.unix_mode().is_some_and(|m| m & 0o170_000 == 0o120_000),
                raw.encrypted(),
            )
        };
        if encrypted {
            out.push(Member {
                path,
                kind: if is_dir {
                    MemberKind::Folder
                } else {
                    MemberKind::File
                },
                data: Vec::new(),
                mtime: Mtime::new(0),
                needs_password: true,
            });
            continue;
        }
        let file = archive.by_index(index).map_err(|e| match e {
            zip::result::ZipError::UnsupportedArchive(_) => ArchiveError::Unsupported,
            _ => ArchiveError::Damaged,
        })?;
        let modified = file
            .last_modified()
            .and_then(|t| {
                time_to_seconds(
                    t.year(),
                    t.month(),
                    t.day(),
                    t.hour(),
                    t.minute(),
                    t.second(),
                )
            })
            .map_or(Mtime::new(0), mtime);
        if is_dir {
            out.push(Member {
                path,
                kind: MemberKind::Folder,
                data: Vec::new(),
                mtime: modified,
                needs_password: false,
            });
            continue;
        }
        let data = read_bounded(file, &mut left)?;
        out.push(Member {
            path,
            kind: if symlink {
                MemberKind::Link
            } else {
                MemberKind::File
            },
            data: if symlink { Vec::new() } else { data },
            mtime: modified,
            needs_password: false,
        });
    }
    Ok(out)
}

/// Seconds since 1970 for a calendar time; `None` outside what a zip can hold.
fn time_to_seconds(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<u64> {
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = u64::from(year);
    let leap = |y: u64| (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400);
    let mut days: u64 = (1970..y).map(|v| if leap(v) { 366 } else { 365 }).sum();
    let lengths = [
        31,
        if leap(y) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    days = days.saturating_add(
        lengths
            .iter()
            .take(usize::from(month).saturating_sub(1))
            .sum::<u64>(),
    );
    days = days.saturating_add(u64::from(day).saturating_sub(1));
    Some(
        days.saturating_mul(86_400)
            .saturating_add(u64::from(hour) * 3600)
            .saturating_add(u64::from(minute) * 60)
            .saturating_add(u64::from(second)),
    )
}

fn pack_zip(members: &[Member]) -> Result<Vec<u8>, ArchiveError> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for m in members {
        let name = m.path.trim_end_matches('/');
        match m.kind {
            MemberKind::Folder => writer
                .add_directory(name, options)
                .map_err(|_e| ArchiveError::Damaged)?,
            MemberKind::File => {
                writer
                    .start_file(name, options)
                    .map_err(|_e| ArchiveError::Damaged)?;
                writer
                    .write_all(&m.data)
                    .map_err(|_e| ArchiveError::Damaged)?;
            }
            MemberKind::Link => return Err(ArchiveError::Unsupported),
        }
    }
    let cursor = writer.finish().map_err(|_e| ArchiveError::Damaged)?;
    Ok(cursor.into_inner())
}

fn unpack_tar<R: Read>(reader: R) -> Result<Vec<Member>, ArchiveError> {
    let mut archive = tar::Archive::new(reader);
    let mut left = BOUND;
    let mut out = Vec::new();
    let entries = archive.entries().map_err(|_e| ArchiveError::NotAnArchive)?;
    for entry in entries {
        let entry = entry.map_err(|_e| ArchiveError::Damaged)?;
        let kind = entry.header().entry_type();
        let path = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let modified = mtime(entry.header().mtime().unwrap_or(0));
        let member_kind = if kind.is_dir() {
            MemberKind::Folder
        } else if kind.is_file() {
            MemberKind::File
        } else if kind.is_symlink() || kind.is_hard_link() {
            MemberKind::Link
        } else {
            continue; // devices, FIFOs, extended headers
        };
        let data = if member_kind == MemberKind::File {
            read_bounded(entry, &mut left)?
        } else {
            Vec::new()
        };
        out.push(Member {
            path,
            kind: member_kind,
            data,
            mtime: modified,
            needs_password: false,
        });
    }
    Ok(out)
}

fn pack_tar<W: Write>(sink: &mut W, members: &[Member]) -> Result<(), ArchiveError> {
    let mut builder = tar::Builder::new(sink);
    for m in members {
        let mut header = tar::Header::new_gnu();
        header.set_mtime(m.mtime.millis() / 1000);
        match m.kind {
            MemberKind::Folder => {
                header.set_entry_type(tar::EntryType::Directory);
                header.set_mode(0o755);
                header.set_size(0);
                builder
                    .append_data(
                        &mut header,
                        format!("{}/", m.path.trim_end_matches('/')),
                        std::io::empty(),
                    )
                    .map_err(|_e| ArchiveError::Damaged)?;
            }
            MemberKind::File => {
                header.set_entry_type(tar::EntryType::Regular);
                header.set_mode(0o644);
                header.set_size(u64::try_from(m.data.len()).map_err(|_e| ArchiveError::TooLarge)?);
                builder
                    .append_data(&mut header, &m.path, m.data.as_slice())
                    .map_err(|_e| ArchiveError::Damaged)?;
            }
            MemberKind::Link => return Err(ArchiveError::Unsupported),
        }
    }
    builder.finish().map_err(|_e| ArchiveError::Damaged)
}
