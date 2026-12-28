#![cfg(feature = "archive")]

//! The real codec: the shared suite, crafted hostile archives through the whole extract on
//! `MemFs` (F11), a bomb, an encrypted member, and the system's own tools reading what it makes.

use std::io::Write;

use alder_fileops::archive::{
    ArchiveError, Codec, Format, Member, MemberKind, Refusal, Staging, Step,
};
use alder_fileops::job::{JobMachine, prepare, run};
use alder_fileops::{FileSpec, MemFs, Path, Tree, WriteMode, conformance};
use alder_fileops_gio::archive::RealCodec;
use alder_fileops_kernel as kernel;

fn p(text: &str) -> Path {
    Path::parse(text).expect("path")
}

#[test]
fn the_real_codec_passes_the_suite() {
    conformance::archive(&RealCodec).expect("conformance");
}

/// A tar written byte by byte, so it can hold what `tar::Builder` refuses to write.
fn crafted_tar(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, kind, data) in entries {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        header[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = *kind;
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let sum: u32 = header.iter().map(|b| u32::from(*b)).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&header);
        out.extend_from_slice(data);
        out.extend(std::iter::repeat_n(0u8, (512 - data.len() % 512) % 512));
    }
    out.extend(std::iter::repeat_n(0u8, 1024));
    out
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(bytes).expect("write");
    e.finish().expect("finish")
}

#[test]
fn a_crafted_tar_is_extracted_without_leaving_the_folder() {
    let tar = crafted_tar(&[
        ("good/a.txt", b'0', b"alpha"),
        ("../outside.txt", b'0', b"out"),
        ("/etc/abs.txt", b'0', b"abs"),
        ("good/ln", b'2', b""),
        ("good/ln/through.txt", b'0', b"through"),
        ("good/b.txt", b'0', b"beta"),
    ]);
    let members = RealCodec
        .unpack(Format::TarGz, &gzip(&tar))
        .expect("unpack");
    assert!(
        members.iter().any(|m| m.path == "../outside.txt"),
        "read as written"
    );
    assert!(members.iter().any(|m| m.kind == MemberKind::Link));

    let mut fs = MemFs::build()
        .folder("/w/out")
        .file("/w/keep.txt", FileSpec::text("k"))
        .finish()
        .expect("fs");
    fs.write(&p("/w/crafted.tar.gz"), &gzip(&tar), WriteMode::CreateNew)
        .expect("write");
    let before: Vec<String> = list_all(&fs);
    let mut staging =
        Staging::extract(&fs, &RealCodec, &p("/w/crafted.tar.gz"), &p("/w/out"), 1).expect("stage");
    while matches!(
        staging.step(&mut fs, &RealCodec).expect("step"),
        Step::More(_)
    ) {}
    let prepared = prepare(&fs, &staging.request()).expect("prepare");
    let machine = JobMachine::start(prepared, kernel::Policy::default()).expect("start");
    let ran = run(machine, &mut fs, |_| None);
    assert!(ran.finished);
    alder_fileops::archive::finish(&mut fs, staging.stage()).expect("finish");
    let why: Vec<(&str, Refusal)> = staging
        .refused()
        .iter()
        .map(|r| (r.path.as_str(), r.why))
        .collect();
    assert_eq!(
        why,
        vec![
            ("../outside.txt", Refusal::ParentSegment),
            ("/etc/abs.txt", Refusal::Absolute),
            ("good/ln", Refusal::Link),
            ("good/ln/through.txt", Refusal::UnderNonFolder),
        ]
    );
    assert_eq!(fs.read(&p("/w/out/good/a.txt")).expect("a"), b"alpha");
    assert_eq!(fs.read(&p("/w/out/good/b.txt")).expect("b"), b"beta");
    let new: Vec<String> = list_all(&fs)
        .into_iter()
        .filter(|x| !before.contains(x))
        .collect();
    assert!(new.iter().all(|n| n.starts_with("/w/out/")), "{new:?}");
}

fn list_all(fs: &MemFs) -> Vec<String> {
    fn walk(fs: &MemFs, dir: &Path, out: &mut Vec<String>) {
        for e in fs.list(dir).expect("list") {
            let path = dir.join(&e.name);
            out.push(path.to_string());
            if e.kind == alder_fileops::EntryKind::Folder {
                walk(fs, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(fs, &Path::root(), &mut out);
    out
}

#[test]
fn a_zip_with_hostile_names_reads_as_written() {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    w.start_file("../up.txt", o).expect("start");
    w.write_all(b"up").expect("write");
    w.start_file("/abs.txt", o).expect("start");
    w.write_all(b"abs").expect("write");
    w.start_file("ok.txt", o).expect("start");
    w.write_all(b"ok").expect("write");
    let bytes = w.finish().expect("finish").into_inner();
    let members = RealCodec.unpack(Format::Zip, &bytes).expect("unpack");
    let (planned, refused) = alder_fileops::archive::confine(&members);
    assert_eq!(planned.len(), 1);
    assert_eq!(refused.len(), 2);
}

#[test]
fn a_bomb_is_stopped_at_the_bound() {
    // 1.5 GiB of zeros compresses to a few MB; it must not be allocated.
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let zeros = vec![0u8; 1 << 20];
    let mut header = [0u8; 512];
    header[..8].copy_from_slice(b"bomb.bin");
    header[100..108].copy_from_slice(b"0000644\0");
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    let size: u64 = 3 << 29;
    header[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
    header[136..148].copy_from_slice(b"00000000000\0");
    header[148..156].copy_from_slice(b"        ");
    header[156] = b'0';
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    let sum: u32 = header.iter().map(|b| u32::from(*b)).sum();
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    e.write_all(&header).expect("header");
    for _ in 0..(3 << 9) {
        e.write_all(&zeros).expect("zeros");
    }
    let bytes = e.finish().expect("finish");
    assert!(bytes.len() < 8 << 20, "the bomb is small: {}", bytes.len());
    assert_eq!(
        RealCodec.unpack(Format::TarGz, &bytes),
        Err(ArchiveError::TooLarge)
    );
}

#[test]
fn the_system_reads_what_it_makes() {
    let members = vec![
        Member::folder("d"),
        Member::file("d/a.txt", b"alpha\n"),
        Member::file("b.txt", b"beta\n"),
    ];
    let dir = std::env::temp_dir().join(format!("alder-archive-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let mut checked = 0;
    for (format, tool, args) in [
        (Format::Zip, "unzip", vec!["-l"]),
        (Format::TarGz, "tar", vec!["-tzf"]),
        (Format::TarZst, "tar", vec!["--zstd", "-tf"]),
    ] {
        let file = dir.join(format!("x.{}", format.extension()));
        std::fs::write(&file, RealCodec.pack(format, &members).expect("pack")).expect("write");
        let Ok(out) = std::process::Command::new(tool)
            .args(&args)
            .arg(&file)
            .output()
        else {
            continue; // the tool is not here
        };
        if !out.status.success() && out.stdout.is_empty() && format == Format::TarZst {
            continue; // a tar without zstd
        }
        assert!(
            out.status.success(),
            "{tool} {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("a.txt") && text.contains("b.txt"), "{text}");
        checked += 1;
    }
    std::fs::remove_dir_all(&dir).expect("cleanup");
    eprintln!("system tools checked: {checked}");
}

#[test]
fn an_encrypted_zip_member_says_it_needs_a_password() {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    w.start_file("secret.txt", o).expect("start");
    w.write_all(b"hidden").expect("write");
    w.start_file("plain.txt", o).expect("start");
    w.write_all(b"open").expect("write");
    let mut bytes = w.finish().expect("finish").into_inner();
    // Set the "encrypted" bit of the first member in its local header and in the directory.
    bytes[6] |= 1;
    let central = bytes
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .expect("central directory");
    bytes[central + 8] |= 1;
    let members = RealCodec.unpack(Format::Zip, &bytes).expect("unpack");
    let secret = members
        .iter()
        .find(|m| m.path == "secret.txt")
        .expect("secret");
    assert!(secret.needs_password && secret.data.is_empty());
    let plain = members
        .iter()
        .find(|m| m.path == "plain.txt")
        .expect("plain");
    assert!(!plain.needs_password && plain.data == b"open");
    let (planned, refused) = alder_fileops::archive::confine(&members);
    assert_eq!(planned.len(), 1);
    assert_eq!(refused[0].why, Refusal::NeedsPassword);
}

#[test]
fn every_format_is_browsed_and_one_entry_opened() {
    use alder_fileops::{Archives, EntryKind};
    let members = vec![
        Member::folder("d"),
        Member::file("d/a.txt", b"alpha"),
        Member::file("b.txt", b"beta"),
    ];
    for format in [Format::Zip, Format::TarGz, Format::TarZst] {
        let mut fs = MemFs::build().folder("/w/tmp").finish().expect("fs");
        let path = p(&format!("/w/x.{}", format.extension()));
        fs.write(
            &path,
            &RealCodec.pack(format, &members).expect("pack"),
            WriteMode::CreateNew,
        )
        .expect("write");
        let opened = Archives::new(RealCodec).open(&fs, &path).expect("open");
        assert_eq!(opened.info().format, format);
        assert_eq!(opened.space_needed().bytes(), 9);
        let top: Vec<(String, EntryKind)> = opened
            .list(&Path::root())
            .expect("list")
            .into_iter()
            .map(|e| (e.name.to_string(), e.kind))
            .collect();
        assert_eq!(
            top,
            vec![
                ("b.txt".to_owned(), EntryKind::File),
                ("d".to_owned(), EntryKind::Folder)
            ],
            "{format:?}"
        );
        let at = opened
            .open_entry(&mut fs, &p("/d/a.txt"), &p("/w/tmp"))
            .expect("open entry");
        assert_eq!(fs.read(&at).expect("read"), b"alpha");
    }
}
