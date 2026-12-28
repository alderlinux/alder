//! The real side of `alder-fileops`' [`Codec`]: zip, tar.gz and tar.zst (#738).
//!
//! Provides both the in-memory [`Codec`] port (for `MemFs` tests and conformance) and streaming
//! file-to-file methods ([`RealCodec::extract_file`], [`RealCodec::compress_files`],
//! [`RealCodec::list_file`]) that stream directly from/to [`std::fs::File`] in fixed 64 KiB
//! chunks without buffering entire archives or all extracted members in RAM.
//!
//! # What it promises
//!
//! - **A bound.** Every read stops at the configured byte limit (default [`BOUND`], returning
//!   [`ArchiveError::TooLarge`]): readers are capped as they decompress, so a decompression bomb
//!   is stopped without allocating or filling disk.
//! - **Confinement (F11).** Streaming extraction routes every member path through
//!   [`alder_fileops::archive::Confiner`]; absolute paths, `..` segments, links, encrypted
//!   members, duplicates, and entries under non-folders are refused without touching disk.
//! - **Cancellation.** Streaming extraction and compression check the cancellation flag between
//!   entries and on every chunk, cleaning up any partially written file on cancellation or error.
//! - **Encrypted zip members** are returned/reported with `needs_password` and no data. Making an
//!   encrypted archive, and reading AES ones, is not supported ([`ArchiveError::Unsupported`]).
//!
//! # Named assumptions
//!
//! 1. The `zip`, `tar`, `flate2` and `zstd` crates read the formats as their specifications say.
//! 2. A zip entry's modification time is taken as written, without a timezone.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Cursor, Read, Seek, Write};
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use alder_fileops::archive::{
    ArchiveError, BOUND, Codec, ConfineOutcome, Confiner, Format, Member, MemberKind, Refused,
};
use alder_fileops::{FsError, Mtime, Name};

/// Chunk size used when streaming between archive readers/writers and disk files (64 KiB).
const STREAM_CHUNK: usize = 64 * 1024;

/// Summary returned by [`RealCodec::extract_file`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtractReport {
    pub extracted_files: usize,
    pub extracted_folders: usize,
    pub bytes_written: u64,
    pub refused: Vec<Refused>,
}

/// One disk entry to stream into an archive via [`RealCodec::compress_files`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamEntry {
    pub disk_path: PathBuf,
    pub member_path: String,
    pub kind: MemberKind,
    pub mtime: Mtime,
}

/// Header-only summary of one archive member returned by [`RealCodec::list_file`] without
/// buffering payloads in RAM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveEntrySummary {
    pub path: String,
    pub kind: MemberKind,
    pub size: u64,
    pub mtime: Mtime,
    pub needs_password: bool,
}

/// The codec for every [`Format`].
#[derive(Clone, Copy, Debug, Default)]
pub struct RealCodec;

impl Codec for RealCodec {
    fn unpack(&self, format: Format, bytes: &[u8]) -> Result<Vec<Member>, ArchiveError> {
        match format {
            Format::Zip => unpack_zip_reader(Cursor::new(bytes), bytes.starts_with(b"PK")),
            Format::TarGz => unpack_tar_reader(flate2::read::GzDecoder::new(bytes)),
            Format::TarZst => {
                let decoder = zstd::stream::read::Decoder::new(bytes)
                    .map_err(|_e| ArchiveError::NotAnArchive)?;
                unpack_tar_reader(decoder)
            }
        }
    }

    fn pack(&self, format: Format, members: &[Member]) -> Result<Vec<u8>, ArchiveError> {
        if members.iter().any(|m| m.kind == MemberKind::Link) {
            return Err(ArchiveError::Unsupported);
        }
        match format {
            Format::Zip => {
                let mut cursor = Cursor::new(Vec::new());
                pack_zip_writer(&mut cursor, members)?;
                Ok(cursor.into_inner())
            }
            Format::TarGz => {
                let mut encoder =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                pack_tar_writer(&mut encoder, members)?;
                encoder.finish().map_err(|_e| ArchiveError::Damaged)
            }
            Format::TarZst => {
                let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 3)
                    .map_err(|_e| ArchiveError::Damaged)?;
                pack_tar_writer(&mut encoder, members)?;
                encoder.finish().map_err(|_e| ArchiveError::Damaged)
            }
        }
    }
}

impl RealCodec {
    /// Streams `archive_path` directly into `stage_dir` using [`BOUND`] as the unpacked byte cap,
    /// enforcing F11 confinement via [`Confiner`] and checking `cancel` between entries and on
    /// every 64 KiB chunk.
    pub fn extract_file(
        &self,
        format: Format,
        archive_path: &FsPath,
        stage_dir: &FsPath,
        cancel: &AtomicBool,
    ) -> Result<ExtractReport, ArchiveError> {
        self.extract_file_bounded(format, archive_path, stage_dir, BOUND, cancel)
    }

    /// Streams `archive_path` directly into `stage_dir` with an explicit unpacked byte cap.
    pub fn extract_file_bounded(
        &self,
        format: Format,
        archive_path: &FsPath,
        stage_dir: &FsPath,
        max_bytes: u64,
        cancel: &AtomicBool,
    ) -> Result<ExtractReport, ArchiveError> {
        check_cancelled(cancel)?;
        fs::create_dir_all(stage_dir).map_err(|_e| ArchiveError::Fs(FsError::Io))?;
        match format {
            Format::Zip => {
                let file = open_archive_file(archive_path)?;
                let looks_zip = starts_with_pk(&file);
                extract_zip_streaming(
                    BufReader::new(file),
                    looks_zip,
                    stage_dir,
                    max_bytes,
                    cancel,
                )
            }
            Format::TarGz => {
                let file = open_archive_file(archive_path)?;
                extract_tar_streaming(
                    flate2::read::GzDecoder::new(BufReader::new(file)),
                    stage_dir,
                    max_bytes,
                    cancel,
                )
            }
            Format::TarZst => {
                let file = open_archive_file(archive_path)?;
                let decoder = zstd::stream::read::Decoder::new(BufReader::new(file))
                    .map_err(|_e| ArchiveError::NotAnArchive)?;
                extract_tar_streaming(decoder, stage_dir, max_bytes, cancel)
            }
        }
    }

    /// Streams `entries` directly from disk into a newly created archive at `dest_archive`,
    /// capping total input bytes at [`BOUND`] and cleaning up `dest_archive` on error or cancel.
    pub fn compress_files(
        &self,
        format: Format,
        entries: &[StreamEntry],
        dest_archive: &FsPath,
        cancel: &AtomicBool,
    ) -> Result<u64, ArchiveError> {
        self.compress_files_bounded(format, entries, dest_archive, BOUND, cancel)
    }

    /// Streams `entries` directly from disk into a newly created archive at `dest_archive` with
    /// an explicit byte cap.
    pub fn compress_files_bounded(
        &self,
        format: Format,
        entries: &[StreamEntry],
        dest_archive: &FsPath,
        max_bytes: u64,
        cancel: &AtomicBool,
    ) -> Result<u64, ArchiveError> {
        if entries.iter().any(|e| e.kind == MemberKind::Link) {
            return Err(ArchiveError::Unsupported);
        }
        check_cancelled(cancel)?;
        let out_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest_archive)
            .map_err(|e| map_fs_err(e, dest_archive))?;
        let result = match format {
            Format::Zip => {
                compress_zip_streaming(BufWriter::new(out_file), entries, max_bytes, cancel)
            }
            Format::TarGz => {
                let mut encoder = flate2::write::GzEncoder::new(
                    BufWriter::new(out_file),
                    flate2::Compression::default(),
                );
                let written = compress_tar_streaming(&mut encoder, entries, max_bytes, cancel)?;
                encoder
                    .finish()
                    .and_then(|mut w| w.flush())
                    .map_err(|_e| ArchiveError::Damaged)?;
                Ok(written)
            }
            Format::TarZst => {
                let mut encoder = zstd::stream::write::Encoder::new(BufWriter::new(out_file), 3)
                    .map_err(|_e| ArchiveError::Damaged)?;
                let written = compress_tar_streaming(&mut encoder, entries, max_bytes, cancel)?;
                encoder
                    .finish()
                    .and_then(|mut w| w.flush())
                    .map_err(|_e| ArchiveError::Damaged)?;
                Ok(written)
            }
        };
        if result.is_err() {
            let _ = fs::remove_file(dest_archive);
        }
        result
    }

    /// Lists archive entries by streaming headers directly from disk without buffering member
    /// file payloads in RAM.
    pub fn list_file(
        &self,
        format: Format,
        archive_path: &FsPath,
    ) -> Result<Vec<ArchiveEntrySummary>, ArchiveError> {
        match format {
            Format::Zip => {
                let file = open_archive_file(archive_path)?;
                let looks_zip = starts_with_pk(&file);
                let mut archive = open_zip(BufReader::new(file), looks_zip)?;
                let mut out = Vec::with_capacity(archive.len());
                for index in 0..archive.len() {
                    let raw = archive
                        .by_index_raw(index)
                        .map_err(|_e| ArchiveError::Damaged)?;
                    let path = String::from_utf8_lossy(raw.name_raw()).into_owned();
                    let is_dir = raw.is_dir();
                    let symlink = raw.unix_mode().is_some_and(|m| m & 0o170_000 == 0o120_000);
                    let encrypted = raw.encrypted();
                    let modified = zip_mtime(raw.last_modified());
                    let kind = if is_dir {
                        MemberKind::Folder
                    } else if symlink && !encrypted {
                        MemberKind::Link
                    } else {
                        MemberKind::File
                    };
                    out.push(ArchiveEntrySummary {
                        path,
                        kind,
                        size: if kind == MemberKind::File && !encrypted {
                            raw.size()
                        } else {
                            0
                        },
                        mtime: modified,
                        needs_password: encrypted,
                    });
                }
                Ok(out)
            }
            Format::TarGz => {
                let file = open_archive_file(archive_path)?;
                list_tar_streaming(flate2::read::GzDecoder::new(BufReader::new(file)))
            }
            Format::TarZst => {
                let file = open_archive_file(archive_path)?;
                let decoder = zstd::stream::read::Decoder::new(BufReader::new(file))
                    .map_err(|_e| ArchiveError::NotAnArchive)?;
                list_tar_streaming(decoder)
            }
        }
    }
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), ArchiveError> {
    if cancel.load(Ordering::Relaxed) {
        Err(ArchiveError::Fs(FsError::Interrupted))
    } else {
        Ok(())
    }
}

fn open_archive_file(path: &FsPath) -> Result<File, ArchiveError> {
    File::open(path).map_err(|e| map_fs_err(e, path))
}

fn map_fs_err(err: io::Error, path: &FsPath) -> ArchiveError {
    let parsed = alder_fileops::Path::parse(&path.to_string_lossy()).ok();
    let fs_err = match (err.kind(), parsed) {
        (io::ErrorKind::NotFound, Some(p)) => FsError::NotFound(p),
        (io::ErrorKind::AlreadyExists, Some(p)) => FsError::Exists(p),
        (io::ErrorKind::PermissionDenied, Some(p)) => FsError::PermissionDenied(p),
        (io::ErrorKind::Interrupted, _) => FsError::Interrupted,
        _ => FsError::Io,
    };
    ArchiveError::Fs(fs_err)
}

fn starts_with_pk(file: &File) -> bool {
    let mut clone = match file.try_clone() {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut magic = [0u8; 2];
    let ok = clone.read_exact(&mut magic).is_ok() && magic == *b"PK";
    let _ = clone.rewind();
    ok
}

fn open_zip<R: Read + Seek>(
    reader: R,
    looks_zip: bool,
) -> Result<zip::ZipArchive<R>, ArchiveError> {
    zip::ZipArchive::new(reader).map_err(|e| match e {
        zip::result::ZipError::InvalidArchive(_) | zip::result::ZipError::Io(_) => {
            // A cut archive lacks its central directory: damaged if it begins like a zip.
            if looks_zip {
                ArchiveError::Damaged
            } else {
                ArchiveError::NotAnArchive
            }
        }
        zip::result::ZipError::UnsupportedArchive(_) => ArchiveError::Unsupported,
        _ => ArchiveError::NotAnArchive,
    })
}

fn zip_mtime(dt: Option<zip::DateTime>) -> Mtime {
    dt.and_then(|t| {
        time_to_seconds(
            t.year(),
            t.month(),
            t.day(),
            t.hour(),
            t.minute(),
            t.second(),
        )
    })
    .map_or(Mtime::new(0), mtime)
}

fn stage_path(stage_dir: &FsPath, segments: &[Name]) -> PathBuf {
    let mut out = stage_dir.to_path_buf();
    for seg in segments {
        out.push(seg.as_str());
    }
    out
}

/// Copies from `reader` into `writer` in fixed 64 KiB chunks, enforcing a remaining byte budget
/// (`left`) and checking `cancel` on every chunk. Returns the bytes copied.
fn copy_bounded_cancellable<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    left: &mut u64,
    cancel: &AtomicBool,
) -> Result<u64, ArchiveError> {
    let mut buf = vec![0u8; STREAM_CHUNK];
    let mut copied = 0u64;
    loop {
        check_cancelled(cancel)?;
        let n = reader.read(&mut buf).map_err(|_e| ArchiveError::Damaged)?;
        if n == 0 {
            break;
        }
        let n_u64 = u64::try_from(n).unwrap_or(u64::MAX);
        if n_u64 > *left {
            return Err(ArchiveError::TooLarge);
        }
        *left = left.saturating_sub(n_u64);
        copied = copied.saturating_add(n_u64);
        writer
            .write_all(&buf[..n])
            .map_err(|_e| ArchiveError::Fs(FsError::Io))?;
    }
    Ok(copied)
}

/// Streams one allowed file entry onto disk under `stage_dir`, removing the partial file if
/// bounded copy or cancellation fails.
fn write_streamed_file<R: Read>(
    target: &FsPath,
    reader: &mut R,
    left: &mut u64,
    cancel: &AtomicBool,
) -> Result<u64, ArchiveError> {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|e| map_fs_err(e, target))?;
    let mut writer = BufWriter::new(file);
    let res = copy_bounded_cancellable(reader, &mut writer, left, cancel).and_then(|n| {
        writer.flush().map_err(|_e| ArchiveError::Fs(FsError::Io))?;
        Ok(n)
    });
    if res.is_err() {
        drop(writer);
        let _ = fs::remove_file(target);
    }
    res
}

fn extract_zip_streaming<R: Read + Seek>(
    reader: R,
    looks_zip: bool,
    stage_dir: &FsPath,
    max_bytes: u64,
    cancel: &AtomicBool,
) -> Result<ExtractReport, ArchiveError> {
    let mut archive = open_zip(reader, looks_zip)?;
    let mut confiner = Confiner::new();
    let mut left = max_bytes;
    let mut report = ExtractReport::default();

    for index in 0..archive.len() {
        check_cancelled(cancel)?;
        let (path, kind, encrypted) = {
            let raw = archive
                .by_index_raw(index)
                .map_err(|_e| ArchiveError::Damaged)?;
            let path = String::from_utf8_lossy(raw.name_raw()).into_owned();
            let is_dir = raw.is_dir();
            let symlink = raw.unix_mode().is_some_and(|m| m & 0o170_000 == 0o120_000);
            let encrypted = raw.encrypted();
            let kind = if is_dir {
                MemberKind::Folder
            } else if symlink && !encrypted {
                MemberKind::Link
            } else {
                MemberKind::File
            };
            (path, kind, encrypted)
        };
        match confiner.check(&path, kind, encrypted) {
            ConfineOutcome::Refused(why) => {
                report.refused.push(Refused { path, why });
            }
            ConfineOutcome::Skip => {}
            ConfineOutcome::Allow {
                parents,
                path: rel,
                folder,
            } => {
                for parent in parents {
                    let p = stage_path(stage_dir, &parent);
                    fs::create_dir_all(&p).map_err(|_e| ArchiveError::Fs(FsError::Io))?;
                    report.extracted_folders = report.extracted_folders.saturating_add(1);
                }
                let target = stage_path(stage_dir, &rel);
                if folder {
                    fs::create_dir_all(&target).map_err(|_e| ArchiveError::Fs(FsError::Io))?;
                    report.extracted_folders = report.extracted_folders.saturating_add(1);
                } else {
                    let mut entry = archive.by_index(index).map_err(|e| match e {
                        zip::result::ZipError::UnsupportedArchive(_) => ArchiveError::Unsupported,
                        _ => ArchiveError::Damaged,
                    })?;
                    let written = write_streamed_file(&target, &mut entry, &mut left, cancel)?;
                    report.extracted_files = report.extracted_files.saturating_add(1);
                    report.bytes_written = report.bytes_written.saturating_add(written);
                }
            }
        }
    }
    Ok(report)
}

fn extract_tar_streaming<R: Read>(
    reader: R,
    stage_dir: &FsPath,
    max_bytes: u64,
    cancel: &AtomicBool,
) -> Result<ExtractReport, ArchiveError> {
    let mut archive = tar::Archive::new(reader);
    let mut confiner = Confiner::new();
    let mut left = max_bytes;
    let mut report = ExtractReport::default();

    let entries = archive.entries().map_err(|_e| ArchiveError::NotAnArchive)?;
    for entry in entries {
        check_cancelled(cancel)?;
        let mut entry = entry.map_err(|_e| ArchiveError::Damaged)?;
        let kind = entry.header().entry_type();
        let path = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let member_kind = if kind.is_dir() {
            MemberKind::Folder
        } else if kind.is_file() {
            MemberKind::File
        } else if kind.is_symlink() || kind.is_hard_link() {
            MemberKind::Link
        } else {
            continue; // devices, FIFOs, extended headers
        };
        match confiner.check(&path, member_kind, false) {
            ConfineOutcome::Refused(why) => {
                report.refused.push(Refused { path, why });
            }
            ConfineOutcome::Skip => {}
            ConfineOutcome::Allow {
                parents,
                path: rel,
                folder,
            } => {
                for parent in parents {
                    let p = stage_path(stage_dir, &parent);
                    fs::create_dir_all(&p).map_err(|_e| ArchiveError::Fs(FsError::Io))?;
                    report.extracted_folders = report.extracted_folders.saturating_add(1);
                }
                let target = stage_path(stage_dir, &rel);
                if folder {
                    fs::create_dir_all(&target).map_err(|_e| ArchiveError::Fs(FsError::Io))?;
                    report.extracted_folders = report.extracted_folders.saturating_add(1);
                } else {
                    let written = write_streamed_file(&target, &mut entry, &mut left, cancel)?;
                    report.extracted_files = report.extracted_files.saturating_add(1);
                    report.bytes_written = report.bytes_written.saturating_add(written);
                }
            }
        }
    }
    Ok(report)
}

fn list_tar_streaming<R: Read>(reader: R) -> Result<Vec<ArchiveEntrySummary>, ArchiveError> {
    let mut archive = tar::Archive::new(reader);
    let mut out = Vec::new();
    let entries = archive.entries().map_err(|_e| ArchiveError::NotAnArchive)?;
    for entry in entries {
        let entry = entry.map_err(|_e| ArchiveError::Damaged)?;
        let kind = entry.header().entry_type();
        let path = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let modified = mtime(entry.header().mtime().unwrap_or(0));
        let size = entry.header().size().unwrap_or(0);
        let member_kind = if kind.is_dir() {
            MemberKind::Folder
        } else if kind.is_file() {
            MemberKind::File
        } else if kind.is_symlink() || kind.is_hard_link() {
            MemberKind::Link
        } else {
            continue;
        };
        out.push(ArchiveEntrySummary {
            path,
            kind: member_kind,
            size: if member_kind == MemberKind::File {
                size
            } else {
                0
            },
            mtime: modified,
            needs_password: false,
        });
    }
    Ok(out)
}

/// Reader wrapper that enforces a remaining byte budget and checks a cancellation flag on every
/// read, so `tar::Builder::append_data` streams directly from a `File` without loading into RAM.
struct BoundedCancelReader<'a, R> {
    inner: R,
    left: &'a mut u64,
    written: &'a mut u64,
    cancel: &'a AtomicBool,
    too_large: bool,
    cancelled: bool,
}

impl<R: Read> Read for BoundedCancelReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            self.cancelled = true;
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let n = self.inner.read(buf)?;
        let n_u64 = u64::try_from(n).unwrap_or(u64::MAX);
        if n_u64 > *self.left {
            self.too_large = true;
            return Err(io::Error::other("too large"));
        }
        *self.left = self.left.saturating_sub(n_u64);
        *self.written = self.written.saturating_add(n_u64);
        Ok(n)
    }
}

fn compress_zip_streaming<W: Write + Seek>(
    sink: W,
    entries: &[StreamEntry],
    max_bytes: u64,
    cancel: &AtomicBool,
) -> Result<u64, ArchiveError> {
    let mut writer = zip::ZipWriter::new(sink);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut left = max_bytes;
    let mut total_written = 0u64;
    for entry in entries {
        check_cancelled(cancel)?;
        let name = entry.member_path.trim_end_matches('/');
        match entry.kind {
            MemberKind::Folder => writer
                .add_directory(name, options)
                .map_err(|_e| ArchiveError::Damaged)?,
            MemberKind::File => {
                writer
                    .start_file(name, options)
                    .map_err(|_e| ArchiveError::Damaged)?;
                let file =
                    File::open(&entry.disk_path).map_err(|e| map_fs_err(e, &entry.disk_path))?;
                let mut reader = BufReader::new(file);
                let n = copy_bounded_cancellable(&mut reader, &mut writer, &mut left, cancel)?;
                total_written = total_written.saturating_add(n);
            }
            MemberKind::Link => return Err(ArchiveError::Unsupported),
        }
    }
    let mut inner = writer.finish().map_err(|_e| ArchiveError::Damaged)?;
    inner.flush().map_err(|_e| ArchiveError::Fs(FsError::Io))?;
    Ok(total_written)
}

fn compress_tar_streaming<W: Write>(
    sink: &mut W,
    entries: &[StreamEntry],
    max_bytes: u64,
    cancel: &AtomicBool,
) -> Result<u64, ArchiveError> {
    let mut builder = tar::Builder::new(sink);
    let mut left = max_bytes;
    let mut total_written = 0u64;
    for entry in entries {
        check_cancelled(cancel)?;
        let mut header = tar::Header::new_gnu();
        header.set_mtime(entry.mtime.millis() / 1000);
        match entry.kind {
            MemberKind::Folder => {
                header.set_entry_type(tar::EntryType::Directory);
                header.set_mode(0o755);
                header.set_size(0);
                builder
                    .append_data(
                        &mut header,
                        format!("{}/", entry.member_path.trim_end_matches('/')),
                        io::empty(),
                    )
                    .map_err(|_e| ArchiveError::Damaged)?;
            }
            MemberKind::File => {
                let file =
                    File::open(&entry.disk_path).map_err(|e| map_fs_err(e, &entry.disk_path))?;
                let len = file
                    .metadata()
                    .map_err(|e| map_fs_err(e, &entry.disk_path))?
                    .len();
                if len > left {
                    return Err(ArchiveError::TooLarge);
                }
                header.set_entry_type(tar::EntryType::Regular);
                header.set_mode(0o644);
                header.set_size(len);
                let mut reader = BoundedCancelReader {
                    inner: BufReader::new(file),
                    left: &mut left,
                    written: &mut total_written,
                    cancel,
                    too_large: false,
                    cancelled: false,
                };
                if builder
                    .append_data(&mut header, &entry.member_path, &mut reader)
                    .is_err()
                {
                    if reader.cancelled {
                        return Err(ArchiveError::Fs(FsError::Interrupted));
                    }
                    if reader.too_large {
                        return Err(ArchiveError::TooLarge);
                    }
                    return Err(ArchiveError::Damaged);
                }
            }
            MemberKind::Link => return Err(ArchiveError::Unsupported),
        }
    }
    builder.finish().map_err(|_e| ArchiveError::Damaged)?;
    Ok(total_written)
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

fn unpack_zip_reader<R: Read + Seek>(
    reader: R,
    looks_zip: bool,
) -> Result<Vec<Member>, ArchiveError> {
    let mut archive = open_zip(reader, looks_zip)?;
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
        let modified = zip_mtime(file.last_modified());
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

fn pack_zip_writer<W: Write + Seek>(sink: W, members: &[Member]) -> Result<(), ArchiveError> {
    let mut writer = zip::ZipWriter::new(sink);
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
    writer.finish().map_err(|_e| ArchiveError::Damaged)?;
    Ok(())
}

fn unpack_tar_reader<R: Read>(reader: R) -> Result<Vec<Member>, ArchiveError> {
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

fn pack_tar_writer<W: Write>(sink: &mut W, members: &[Member]) -> Result<(), ArchiveError> {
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
                        io::empty(),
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

#[cfg(test)]
mod tests {
    use alder_fileops::archive::Refusal;

    use super::*;

    #[test]
    fn streaming_compress_list_and_extract_roundtrip_all_formats() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(src.join("docs")).unwrap();
        let big_payload = vec![b'a'; 256 * 1024]; // 4x STREAM_CHUNK
        fs::write(src.join("docs/hello.txt"), b"hello streaming world").unwrap();
        fs::write(src.join("docs/big.bin"), &big_payload).unwrap();

        let entries = vec![
            StreamEntry {
                disk_path: src.join("docs"),
                member_path: "docs".into(),
                kind: MemberKind::Folder,
                mtime: Mtime::new(1_700_000_000_000),
            },
            StreamEntry {
                disk_path: src.join("docs/hello.txt"),
                member_path: "docs/hello.txt".into(),
                kind: MemberKind::File,
                mtime: Mtime::new(1_700_000_000_000),
            },
            StreamEntry {
                disk_path: src.join("docs/big.bin"),
                member_path: "docs/big.bin".into(),
                kind: MemberKind::File,
                mtime: Mtime::new(1_700_000_000_000),
            },
        ];

        let cancel = AtomicBool::new(false);
        for format in [Format::Zip, Format::TarGz, Format::TarZst] {
            let archive_path = dir.path().join(format!("out.{}", format.extension()));
            let written = RealCodec
                .compress_files(format, &entries, &archive_path, &cancel)
                .expect("compress");
            assert_eq!(written, 21 + big_payload.len() as u64);

            let listed = RealCodec.list_file(format, &archive_path).expect("list");
            assert_eq!(listed.len(), 3, "{format:?}");
            assert_eq!(listed[2].size, big_payload.len() as u64);

            let stage = dir.path().join(format!("stage-{format:?}"));
            let report = RealCodec
                .extract_file(format, &archive_path, &stage, &cancel)
                .expect("extract");
            assert!(report.refused.is_empty());
            assert_eq!(report.extracted_files, 2);
            assert_eq!(report.bytes_written, written);
            assert_eq!(
                fs::read(stage.join("docs/hello.txt")).unwrap(),
                b"hello streaming world"
            );
            assert_eq!(fs::read(stage.join("docs/big.bin")).unwrap(), big_payload);
        }
    }

    #[test]
    fn streaming_extract_confines_zip_slip_and_enforces_bound_and_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("hostile.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut w = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            w.start_file("../escape.txt", opts).unwrap();
            w.write_all(b"evil").unwrap();
            w.start_file("/etc/abs.txt", opts).unwrap();
            w.write_all(b"abs").unwrap();
            w.start_file("safe/ok.txt", opts).unwrap();
            w.write_all(b"0123456789").unwrap();
            w.finish().unwrap();
        }

        let cancel = AtomicBool::new(false);
        let stage = dir.path().join("stage");
        let report = RealCodec
            .extract_file(Format::Zip, &zip_path, &stage, &cancel)
            .expect("confined extract");
        assert_eq!(report.extracted_files, 1);
        assert_eq!(report.refused.len(), 2);
        assert_eq!(report.refused[0].why, Refusal::ParentSegment);
        assert_eq!(report.refused[1].why, Refusal::Absolute);
        assert!(!dir.path().join("escape.txt").exists());
        assert_eq!(fs::read(stage.join("safe/ok.txt")).unwrap(), b"0123456789");

        // Tight byte bound stops extraction before writing past limit and cleans partial file.
        let stage_small = dir.path().join("stage-small");
        assert_eq!(
            RealCodec.extract_file_bounded(Format::Zip, &zip_path, &stage_small, 5, &cancel),
            Err(ArchiveError::TooLarge)
        );
        assert!(!stage_small.join("safe/ok.txt").exists());

        // Pre-set cancellation stops immediately.
        let cancelled = AtomicBool::new(true);
        let stage_cancel = dir.path().join("stage-cancel");
        assert_eq!(
            RealCodec.extract_file(Format::Zip, &zip_path, &stage_cancel, &cancelled),
            Err(ArchiveError::Fs(FsError::Interrupted))
        );
    }
}
