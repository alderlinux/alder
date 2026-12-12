//! The parsers never panic, whatever the kernel (or a hostile mount) hands them.

use alder_procfs::parse;
use proptest::prelude::*;

#[test]
fn stat_handles_awkward_command_names() {
    let line = "7 (a) b (c)) S 1 1 1 0 -1 0 0 0 0 0 5 6 0 0 20 0 1 0 999 1 1 1\n";
    let s = parse::stat(line).unwrap();
    assert_eq!(s.comm, "a) b (c)");
    assert_eq!(s.cpu_ticks, 11);
    assert_eq!(s.start.get(), 999);
    assert!(parse::stat("7 (x) S 1").is_err());
    assert!(parse::stat("").is_err());
    assert!(parse::stat(") (").is_err());
}

#[test]
fn the_other_files() {
    assert_eq!(
        parse::status_rss("Name:\tx\nVmRSS:\t  10 kB\n")
            .unwrap()
            .get(),
        10_240
    );
    assert_eq!(parse::status_rss("Name:\tx\n").unwrap().get(), 0);
    assert!(parse::status_rss("VmRSS: 10 MB\n").is_err());
    assert_eq!(parse::cmdline(b"a\0b c\0\0"), "a b c");
    assert_eq!(parse::cmdline(b""), "");
    assert_eq!(
        parse::proc_cgroup("12:cpu:/x\n0::/a/b (deleted)\n")
            .unwrap()
            .to_string(),
        "/a/b"
    );
    assert!(parse::proc_cgroup("1:cpu:/x\n").is_err());
    assert!(parse::proc_cgroup("0::relative\n").is_err());
    assert_eq!(parse::cpu_stat("usage_usec 12\n").unwrap().get(), 12);
    assert!(parse::cpu_stat("user_usec 1\n").is_err());
    assert!(parse::single_number("max\n").is_err());
    let (r, w) = parse::io_stat("8:0 rbytes=1 wbytes=2\n8:1 rbytes=3 wbytes=4\n").unwrap();
    assert_eq!((r.get(), w.get()), (4, 6));
    assert!(
        parse::io_stat(&format!(
            "8:0 rbytes={0} wbytes=1\n8:1 rbytes={0}\n",
            u64::MAX
        ))
        .is_err()
    );
    assert!(parse::proc_io("read_bytes: 1\n").is_err());
}

proptest! {
    #[test]
    fn no_parser_panics_on_text(text in ".{0,300}") {
        let _ = parse::stat(&text);
        let _ = parse::status_rss(&text);
        let _ = parse::proc_io(&text);
        let _ = parse::proc_cgroup(&text);
        let _ = parse::cpu_stat(&text);
        let _ = parse::single_number(&text);
        let _ = parse::io_stat(&text);
    }

    #[test]
    fn no_parser_panics_on_kernel_shaped_text(
        pre in "[0-9]{0,6}", comm in "[ -~]{0,20}", fields in proptest::collection::vec("[0-9a-z-]{0,22}", 0..30),
    ) {
        let line = format!("{pre} ({comm}) {}", fields.join(" "));
        let _ = parse::stat(&line);
    }

    #[test]
    fn cmdline_takes_any_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let _ = parse::cmdline(&bytes);
    }
}
