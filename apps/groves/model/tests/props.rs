use groves_core::curated::CURATED;
use groves_core::definition::{Definition, DefinitionFile, LABEL_ID, Options};
use groves_core::kernel::*;
use groves_core::spec::{HostContext, RootDir, container_spec};
use groves_core::wire::{ContainerStats, ContainerSummary, KEEP_ID_SIZE_SINCE, KeepId, SemVer};
use groves_model::format;
use groves_model::reconcile::reconcile;
use groves_model::stats::cpu_tenths_percent;
use proptest::prelude::*;
use std::collections::BTreeMap;

fn host() -> HostContext {
    HostContext {
        user_name: "user".into(),
        uid: 1000,
        gid: 1000,
        home: "/home/user".into(),
        shell: "bash".into(),
        scripts_dir: "/home/user/.local/share/groves/distrobox/1.8.2.6".into(),
        runtime_dir: Some("/run/user/1000".into()),
        root_dirs: Some(vec![RootDir {
            path: "/usr".into(),
            read_only: true,
        }]),
        net_files: vec!["/etc/hosts".into()],
        var_home: None,
        crun: true,
        selinux_sys: false,
        keep_id: groves_core::wire::KeepId::Sized,
    }
}

fn def(name: &str, own: bool) -> Definition {
    Definition {
        id: GroveId::parse(&"ab".repeat(16)).unwrap(),
        name: GroveName::parse(name).unwrap(),
        image: ImageRef::parse(CURATED[1].image).unwrap(),
        options: Options {
            own_home: own,
            ..Options::default()
        },
        adopted: false,
    }
}

fn summary(name: &str, state: &str, distrobox: bool) -> ContainerSummary {
    let mut labels = BTreeMap::new();
    if distrobox {
        labels.insert("manager".to_owned(), "distrobox".to_owned());
    }
    ContainerSummary {
        id: format!("{:0>64}", name.len()),
        names: vec![name.to_owned()],
        image: "quay.io/toolbx/ubuntu-toolbox:26.04".into(),
        state: state.to_owned(),
        labels: Some(labels),
        ..ContainerSummary::default()
    }
}

#[test]
fn spec_own_home_and_projects() {
    let s = container_spec(&def("rust", true), &host());
    assert_eq!(s.env["HOME"], "/home/user/Groves/rust");
    assert!(
        s.mounts
            .iter()
            .any(|m| m.destination == "/home/user/Groves/rust/Projects")
    );
    assert!(
        !s.mounts
            .iter()
            .any(|m| m.source == "/home/user" && m.destination == "/home/user")
    );
    assert_eq!(s.labels["manager"], "distrobox");
    assert_eq!(s.entrypoint, vec!["/usr/bin/entrypoint"]);
    assert!(s.privileged && s.pids_limit == -1);
    // The API wants the bare value, not the CLI's `label=disable` (Podman 6 refuses that one).
    assert_eq!(s.selinux_opts, ["disable"]);
    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(json["userns"]["nsmode"], "keep-id");
    assert_eq!(json["userns"]["value"], "size=65536");
    assert_eq!(json["netns"]["nsmode"], "host");
}

#[test]
fn spec_plain_keep_id_for_old_podman() {
    let mut h = host();
    h.keep_id = KeepId::Plain;
    let json = serde_json::to_value(container_spec(&def("rust", true), &h)).unwrap();
    assert_eq!(json["userns"]["nsmode"], "keep-id");
    assert!(json["userns"].get("value").is_none());
}

#[test]
fn spec_shared_home_mounts_host_home() {
    let s = container_spec(&def("box", false), &host());
    assert!(
        s.mounts
            .iter()
            .any(|m| m.source == "/home/user" && m.destination == "/home/user")
    );
    assert_eq!(s.env["HOME"], "/home/user");
    assert!(!s.env.contains_key("DISTROBOX_HOST_HOME"));
}

#[test]
fn a_definition_never_claims_an_unrelated_container_by_name() {
    let d = def("shared", true);
    let mine_by_name = summary("shared", "running", true);
    let other = summary("shared", "running", false);
    assert!(
        reconcile(std::slice::from_ref(&d), &[mine_by_name]).groves[0]
            .container
            .is_some()
    );
    let r = reconcile(&[d], &[other]);
    assert!(
        r.groves[0].container.is_none(),
        "not a Distrobox box: not ours"
    );
    assert_eq!(r.groves.len(), 1, "and it is not adopted either");
}

#[test]
fn reconcile_adopts_distrobox_boxes_and_marks_missing() {
    let d = def("rust", true);
    let cs = vec![
        summary("old-box", "exited", true),
        summary("unrelated", "running", false),
    ];
    let r = reconcile(std::slice::from_ref(&d), &cs);
    assert_eq!(r.groves.len(), 2);
    assert!(r.groves[0].container.is_none());
    assert!(r.groves[1].def.adopted && r.groves[1].def.name.as_str() == "old-box");
    let mut labelled = summary("x", "running", true);
    labelled
        .labels
        .as_mut()
        .unwrap()
        .insert(LABEL_ID.into(), d.id.to_string());
    let r = reconcile(&[d], &[labelled]);
    assert!(
        r.groves[0].container.is_some(),
        "matched by label id even if the name differs"
    );
}

#[test]
fn definition_file_round_trip_and_version() {
    let f = DefinitionFile {
        version: 1,
        groves: vec![def("rust", true)],
    };
    let text = f.render().unwrap();
    assert_eq!(DefinitionFile::parse(&text).unwrap(), f);
    assert!(DefinitionFile::parse(&text.replace("\"version\": 1", "\"version\": 9")).is_err());
    assert!(DefinitionFile::parse("{\"version\":1,\"groves\":[{\"id\":\"zz\"}]}").is_err());
}

#[test]
fn bytes_format_like_the_mockups() {
    assert_eq!(format::bytes(6_800_000_000), "6.8 GB");
    assert_eq!(format::bytes(212_000_000), "212 MB");
    assert_eq!(format::bytes(0), "0 B");
}

proptest! {
    // The capability is monotone in the version and switches exactly at 5.4.0.
    #[test]
    fn keep_id_follows_the_version(a in (0u32..8, 0u32..20, 0u32..20), b in (0u32..8, 0u32..20, 0u32..20)) {
        let v = |t: (u32, u32, u32)| SemVer { major: t.0, minor: t.1, patch: t.2 };
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        if KeepId::for_podman(v(lo)) == KeepId::Sized {
            prop_assert_eq!(KeepId::for_podman(v(hi)), KeepId::Sized);
        }
        prop_assert_eq!(KeepId::for_podman(v(a)) == KeepId::Sized, v(a) >= KEEP_ID_SIZE_SINCE);
    }

    // Parsing the printed version gives the same decision, with or without a suffix.
    #[test]
    fn keep_id_from_text(ma in 0u32..10, mi in 0u32..30, pa in 0u32..30, suffix in prop::sample::select(vec!["", "-dev", "-rc1"])) {
        let text = format!("{ma}.{mi}.{pa}{suffix}");
        let v = SemVer { major: ma, minor: mi, patch: pa };
        prop_assert_eq!(KeepId::for_podman_text(&text), Some(KeepId::for_podman(v)));
    }

    // Arbitrary text never panics.
    #[test]
    fn keep_id_text_total(text in ".*") {
        let _ = KeepId::for_podman_text(&text);
    }

    // E3: reconciling twice (feeding the adopted definitions back) equals once.
    #[test]
    fn e3_reconcile_idempotent(names in prop::collection::vec("[a-z][a-z0-9-]{0,8}[a-z0-9]", 0..6), states in prop::collection::vec(prop::bool::ANY, 6)) {
        let cs: Vec<_> = names.iter().enumerate().map(|(i, n)| summary(n, if states[i] { "running" } else { "exited" }, i % 3 != 2)).collect();
        let once = reconcile(&[], &cs);
        let defs: Vec<_> = once.groves.iter().map(|o| o.def.clone()).collect();
        let twice = reconcile(&defs, &cs);
        prop_assert_eq!(once.groves, twice.groves);
    }

    // E1: the specification is total over names and options.
    #[test]
    fn e1_spec_total(name in "[a-z][a-z0-9-]{0,20}[a-z0-9]", own in any::<bool>(), proj in any::<bool>(), cpu in prop::option::of(1u32..64), mem in prop::option::of(any::<u64>())) {
        let mut d = def(&name, own);
        d.options.share_projects = proj; d.options.cpu_limit = cpu; d.options.memory_limit = mem;
        let s = container_spec(&d, &host());
        prop_assert_eq!(&s.name, &name);
        prop_assert_eq!(&s.hostname, &name);
        let _ = serde_json::to_string(&s).unwrap();
    }

    // CPU share never exceeds 100% and never panics.
    #[test]
    fn cpu_bounded(a in any::<u64>(), b in any::<u64>(), c in any::<u64>(), d in any::<u64>(), cores in 0u32..256) {
        let s1 = ContainerStats { cpu_nano: a, system_nano: b, ..Default::default() };
        let s2 = ContainerStats { cpu_nano: c, system_nano: d, ..Default::default() };
        if let Some(t) = cpu_tenths_percent(&s1, &s2, cores) { prop_assert!(t <= 1000); }
    }

    // Names: parse accepts exactly the documented alphabet.
    #[test]
    fn name_alphabet(s in ".{0,70}") {
        let ok = GroveName::parse(&s).is_ok();
        let expect = !s.is_empty() && s.len() <= 63 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && !s.starts_with('-') && !s.ends_with('-');
        prop_assert_eq!(ok, expect);
    }
}

#[test]
fn terminal_choice_prefers_ghostty_then_xdg_then_table() {
    use groves_core::launch::terminal_command;
    let argv = vec!["groves".to_owned(), "enter".to_owned(), "rust".to_owned()];
    let with = |have: &'static [&'static str]| move |n: &str| have.contains(&n);
    assert_eq!(
        terminal_command(&with(&["ghostty", "xterm"]), &argv).unwrap()[..2],
        ["ghostty", "-e"]
    );
    assert_eq!(
        terminal_command(&with(&["xdg-terminal-exec", "xterm"]), &argv).unwrap()[0],
        "xdg-terminal-exec"
    );
    assert_eq!(
        terminal_command(&with(&["konsole"]), &argv).unwrap()[..2],
        ["konsole", "-e"]
    );
    assert!(terminal_command(&with(&[]), &argv).is_none());
}

#[test]
fn vscode_uri_hex_encodes_the_container() {
    let u = groves_core::launch::vscode_folder_uri("rust", "/home/user/Projects");
    assert_eq!(
        u,
        "vscode-remote://attached-container+7b22636f6e7461696e65724e616d65223a2272757374227d/home/user/Projects"
    );
}

#[test]
fn vscode_link_is_the_scheme_handler_form() {
    let l = groves_core::launch::vscode_link("rust", "/p");
    assert!(l.starts_with("vscode://vscode-remote/attached-container+"));
    assert!(l.ends_with("/p"));
}

#[test]
fn update_outputs_are_parsed() {
    use groves_model::update::PackageManager as P;
    assert_eq!(
        P::Apt.count_available(
            "Reading...\nInst libc6 [1] (2 x)\nInst openssl [1] (2 x)\nConf libc6\n"
        ),
        2
    );
    assert_eq!(
        P::Pacman.count_available("linux 6.1-1 -> 6.2-1\nglibc 2.1-1 -> 2.2-1\n"),
        2
    );
    assert_eq!(
        P::Dnf.count_available("\nkernel.x86_64  6.1  updates\nbash.x86_64  5.2  updates\n"),
        2
    );
    assert_eq!(
        P::Apk.count_available("Installed: Available:\nmusl-1.2.5-r0 < 1.2.5-r1\n"),
        1
    );
    assert_eq!(
        P::Apt.package_done("Setting up openssl (3.0) ..."),
        Some("openssl".into())
    );
    assert_eq!(
        P::Apk.package_done("(3/9) Upgrading busybox (1.36 -> 1.37)"),
        Some("busybox".into())
    );
    assert_eq!(
        P::Pacman.package_done("upgrading glibc..."),
        Some("glibc".into())
    );
}

// ---- history, limits, series ----------------------------------------------

mod detail {
    use groves_core::wire::SemVer;
    use groves_model::history::{Entry, KEEP, Kind, civil_from_days, parse_log, render_line, when};
    use groves_model::limits::{
        MIN_MEMORY, Refused, Submitted, Warning, can_update, needs_warning, parse_memory_current,
        submit, update_body, validate,
    };
    use proptest::prelude::*;

    fn kind() -> impl Strategy<Value = Kind> {
        prop_oneof![
            "[a-z:.0-9-]{1,20}".prop_map(|image| Kind::Created { image }),
            any::<u32>().prop_map(|count| Kind::UpdatesFound { count }),
            any::<u32>().prop_map(|packages| Kind::Updated { packages }),
            "[A-Za-z ]{1,12}".prop_map(|name| Kind::Exported { name }),
            "[A-Za-z ]{1,12}".prop_map(|name| Kind::Unexported { name }),
            Just(Kind::Reset),
            Just(Kind::LimitsChanged),
        ]
    }

    proptest! {
        #[test]
        fn a_log_round_trips_newest_first(entries in proptest::collection::vec((0u64..4_000_000_000, kind()), 0..40)) {
            let text: String = entries
                .iter()
                .map(|(at, k)| render_line(&Entry { at: *at, kind: k.clone() }).unwrap())
                .collect();
            let parsed = parse_log(&text);
            prop_assert_eq!(parsed.len(), entries.len().min(KEEP));
            prop_assert!(parsed.windows(2).all(|w| w[0].at >= w[1].at));
        }

        #[test]
        fn garbage_lines_never_break_the_log(junk in ".{0,80}") {
            let line = render_line(&Entry { at: 5, kind: Kind::Reset }).unwrap();
            let parsed = parse_log(&format!("{junk}\n{line}"));
            prop_assert!(parsed.iter().any(|e| e.kind == Kind::Reset));
        }

        #[test]
        fn dates_are_real(days in -1_000_000i64..1_000_000) {
            let (_, m, d) = civil_from_days(days);
            prop_assert!((1..=12).contains(&m) && (1..=31).contains(&d));
        }

        #[test]
        fn scaled_samples_stay_in_range(xs in proptest::collection::vec(any::<u64>(), 0..100), ceiling in any::<u64>()) {
            let out = groves_model::stats::scaled(&xs, ceiling);
            prop_assert_eq!(out.len(), xs.len());
            prop_assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
        }

        #[test]
        fn no_request_the_computer_cannot_honour_passes(cores in 0u32..100, mem in 0u64..(1 << 40), hc in 1u32..64, hm in MIN_MEMORY..(1 << 38)) {
            let r = validate(Some(cores), Some(mem), hc, hm);
            if r.is_ok() {
                prop_assert!(cores >= 1 && cores <= hc && mem >= MIN_MEMORY && mem <= hm);
            }
        }
    }

    #[test]
    fn a_finding_is_recorded_once() {
        use groves_model::history::finding_is_news;
        let found = |at, count| Entry {
            at,
            kind: Kind::UpdatesFound { count },
        };
        assert!(finding_is_news(&[], 3));
        assert!(!finding_is_news(&[], 0));
        assert!(!finding_is_news(&[found(2, 3)], 3));
        assert!(finding_is_news(&[found(2, 3)], 4));
        // After an update, the same count is news again.
        let updated = Entry {
            at: 3,
            kind: Kind::Updated { packages: 3 },
        };
        assert!(finding_is_news(&[updated, found(2, 3)], 3));
    }

    #[test]
    fn dates_in_words() {
        // 2026-12-10 08:02 UTC.
        let now = 1_796_889_720;
        assert_eq!(when(now, now, 0), "Today, 08:02");
        assert_eq!(when(now, now - 86_400, 0), "Yesterday, 08:02");
        assert_eq!(when(now, now - 7 * 86_400, 0), "3 Dec");
        assert_eq!(when(now, now - 400 * 86_400, 0), "5 Nov 2025");
        // A local zone five hours ahead of UTC shows 04:32 UTC as 09:32.
        assert_eq!(
            when(now, now - 8 * 3600 - 30 * 60 + 5 * 3600, 5 * 3600),
            "Today, 09:32"
        );
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn the_warning_says_both_sizes_in_plain_words() {
        let w = needs_warning(true, Some(1_200_000_000), Some(512 * 1_000_000)).unwrap();
        let text = w.message();
        assert!(text.starts_with("This grove is using 1.2 GB. A "), "{text}");
        assert!(text.ends_with(" limit will stop it."), "{text}");
        assert!(text.contains("MB"), "{text}");
        assert!(
            needs_warning(true, None, Some(1 << 30))
                .unwrap()
                .message()
                .contains("could not read")
        );
    }

    #[test]
    fn limits_in_numbers() {
        assert!(can_update(SemVer {
            major: 5,
            minor: 7,
            patch: 0
        }));
        assert!(!can_update(SemVer {
            major: 4,
            minor: 9,
            patch: 3
        }));
        assert_eq!(
            validate(Some(0), None, 8, 1 << 34),
            Err(Refused::Cores { have: 8 })
        );
        assert!(validate(None, None, 8, 1 << 34).is_ok());
        let none = update_body(None, None, 8);
        assert_eq!(none.cpu.unwrap().quota, 800_000);
        assert_eq!(none.memory.unwrap().limit, -1);
        let some = update_body(Some(2), Some(1 << 30), 8);
        assert_eq!(some.cpu.unwrap().quota, 200_000);
    }

    proptest! {
        // GL1: the warning is there whenever a running grove would be given less than it uses,
        // and only then (or when its use is unknown).
        #[test]
        fn gl1_warns_whenever_limit_is_below_use(
            running in any::<bool>(), used in any::<u64>(), limit in proptest::option::of(any::<u64>())
        ) {
            let w = needs_warning(running, Some(used), limit);
            match (running, limit) {
                (true, Some(l)) if l < used => prop_assert_eq!(w, Some(Warning::Below { used, limit: l })),
                _ => prop_assert_eq!(w, None),
            }
            let unknown = needs_warning(running, None, limit);
            prop_assert_eq!(unknown.is_some(), running && limit.is_some());
        }

        // GL1b: the sheet reaches the engine only for an unwarned limit or a confirmed one,
        // and then exactly once with what was asked.
        // The boundary, which random pairs almost never hit: at the use is safe, one under warns.
        #[test]
        fn gl1_the_boundary_is_the_use_itself(used in 1u64..u64::MAX) {
            prop_assert_eq!(needs_warning(true, Some(used), Some(used)), None);
            prop_assert_eq!(
                needs_warning(true, Some(used), Some(used - 1)),
                Some(Warning::Below { used, limit: used - 1 })
            );
        }

        #[test]
        fn gl1_apply_reaches_the_engine_only_when_unwarned_or_confirmed(
            running in any::<bool>(),
            used in proptest::option::of(any::<u64>()),
            cpu in proptest::option::of(1u32..64),
            limit in proptest::option::of(any::<u64>()),
            confirmed in any::<bool>(),
        ) {
            let mut calls = Vec::new();
            let r = submit(running, used, cpu, limit, confirmed, |c, m| calls.push((c, m)));
            match needs_warning(running, used, limit) {
                Some(w) if !confirmed => {
                    prop_assert_eq!(r, Submitted::NeedsConfirmation(w));
                    prop_assert!(calls.is_empty());
                }
                _ => {
                    prop_assert_eq!(r, Submitted::Applied);
                    prop_assert_eq!(calls, vec![(cpu, limit)]);
                }
            }
        }

        // GL3: the text of memory.current reads back as the number written; nothing else is a
        // number (and a failed read is never zero).
        #[test]
        fn gl3_memory_current_reads_back_exactly(n in any::<u64>(), junk in "\\PC{0,12}") {
            prop_assert_eq!(parse_memory_current(&format!("{n}\n")), Some(n));
            prop_assert_eq!(parse_memory_current(&n.to_string()), Some(n));
            if junk.bytes().any(|b| !b.is_ascii_digit()) && junk != "\n" {
                let text = format!("{junk}\n");
                prop_assert_eq!(parse_memory_current(&text), None);
            }
            prop_assert_eq!(parse_memory_current(""), None);
            prop_assert_eq!(parse_memory_current("\n"), None);
            prop_assert_eq!(parse_memory_current("-1\n"), None);
            prop_assert_eq!(parse_memory_current("+5\n"), None);
            prop_assert_eq!(parse_memory_current("18446744073709551616"), None);
        }

        // GL2: removing the CPU limit never throttles: its quota is at least that of any limit
        // `validate` accepts, and a limit of n cores is n periods.
        #[test]
        fn gl2_no_limit_is_never_a_throttle(cores in 1u32..=512, n in 1u32..=512) {
            let none = update_body(None, None, cores).cpu.unwrap();
            prop_assert!(none.quota > 0, "a removal is never -1 or 0");
            prop_assert_eq!(none.quota, i64::from(cores) * none.period as i64);
            if validate(Some(n), None, cores, 1 << 34).is_ok() {
                let some = update_body(Some(n), None, cores).cpu.unwrap();
                prop_assert_eq!(some.quota, i64::from(n) * some.period as i64);
                prop_assert!(none.quota >= some.quota);
            }
        }
    }
}

mod export {
    use groves_model::export::*;
    use proptest::prelude::*;

    const FILE: &str = "[Desktop Entry]\nType=Application\nName=Hotspot\nName[de]=Heißpunkt\nComment=Performance profiler\nExec=hotspot %F\nIcon=hotspot\nTerminal=false\n\n[Desktop Action x]\nName=Other\nExec=other\n";

    #[test]
    fn a_desktop_file_is_read_and_hidden_ones_are_not() {
        let a = parse_desktop("org.kde.hotspot", FILE).unwrap();
        assert_eq!(
            (a.name.as_str(), a.exec.as_str(), a.icon.as_str()),
            ("Hotspot", "hotspot %F", "hotspot")
        );
        assert!(parse_desktop("x", &FILE.replace("Type=Application", "Type=Link")).is_none());
        assert!(
            parse_desktop("x", &format!("{FILE}NoDisplay=true\n")).is_some(),
            "keys after another group do not count"
        );
        assert!(parse_desktop("x", &FILE.replace("Terminal=false", "NoDisplay=true")).is_none());
        let listing = format!(
            "=== b.desktop\n{FILE}=== a.desktop\n{}",
            FILE.replace("Hotspot", "Alpha")
        );
        let apps = parse_listing(&listing);
        assert_eq!(
            apps.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    #[test]
    fn field_codes_go_and_percent_survives() {
        assert_eq!(
            strip_field_codes("hotspot %F --x 100%%"),
            "hotspot --x 100%"
        );
        assert_eq!(strip_field_codes("a %u %U %i"), "a");
    }

    #[test]
    fn the_host_entry_round_trips_and_carries_the_grove() {
        let app = parse_desktop("org.kde.hotspot", FILE).unwrap();
        let entry = host_entry("rust", &app, &Runner::Flatpak, true);
        assert!(entry.contains("Name=Hotspot (on rust)"));
        assert!(entry.contains("Exec=flatpak run --command=groves dev.alderlinux.Groves run rust -- sh -c \"exec hotspot\""));
        let back = parse_exported(&entry).unwrap();
        assert_eq!(
            (
                back.grove.as_str(),
                back.app_id.as_str(),
                back.name.as_str()
            ),
            ("rust", "org.kde.hotspot", "Hotspot")
        );
        assert!(
            parse_exported(&entry.replace("X-Groves-App=org.kde.hotspot", "X-Groves-App=../../x"))
                .is_none()
        );
        // Something Groves did not write is never taken for its own.
        assert!(parse_exported(&FILE.replace("Hotspot", "Hotspot (on rust)")).is_none());
    }

    #[test]
    fn a_command_wrapper_round_trips_and_names_are_plain() {
        let w = wrapper_script("rust", "cargo", &Runner::Program("/usr/bin/groves".into()));
        assert_eq!(parse_wrapper(&w), Some(("rust".into(), "cargo".into())));
        assert!(parse_wrapper("#!/bin/sh\necho hi\n").is_none());
        assert_eq!(check_command(""), Err(BadCommand::Empty));
        for bad in ["a b", "../x", "x;y", ".hidden", "-rf", "a/b", "$(x)"] {
            assert_eq!(check_command(bad), Err(BadCommand::NotAName), "{bad}");
        }
        assert!(check_command("rust-analyzer").is_ok());
    }

    proptest! {
        #[test]
        fn a_wrapper_never_lets_a_name_break_out_of_its_quoting(grove in "[a-z][a-z0-9-]{0,10}", cmd in "[ -~]{1,20}") {
            let w = wrapper_script(&grove, &cmd, &Runner::Flatpak);
            // The exec line is one line, whatever the command's text.
            prop_assert_eq!(w.lines().count(), 3);
            if check_command(&cmd).is_ok() {
                prop_assert_eq!(parse_wrapper(&w), Some((grove, cmd)));
            }
        }

        #[test]
        fn exec_lines_stay_on_one_line(name in "[ -~]{1,20}", exec in "[ -~]{1,30}") {
            let app = App { id: "x".into(), name, comment: String::new(), exec, icon: String::new(), terminal: false };
            let entry = host_entry("g", &app, &Runner::Flatpak, false);
            prop_assert_eq!(entry.lines().filter(|l| l.starts_with("Exec=")).count(), 1);
        }
    }
}

#[test]
fn image_rows_put_used_images_first_and_name_them_short() {
    use groves_core::wire::ImageSummary;
    use groves_model::library::{image_rows, short_name};
    let img = |id: &str, name: &str, size: Option<u64>| ImageSummary {
        id: id.into(),
        names: (!name.is_empty()).then(|| vec![name.to_owned()]),
        size,
        ..ImageSummary::default()
    };
    let images = [
        img("a", "docker.io/library/alpine:3.21", Some(8_000_000)),
        img(
            "b",
            "registry.fedoraproject.org/fedora-toolbox:45",
            Some(2_100_000_000),
        ),
        img("cccccccccccccccccccc", "", None),
    ];
    let rows = image_rows(
        &images,
        &[("b".into(), "rust".into()), ("b".into(), "data".into())],
    );
    assert_eq!(rows[0].title, "fedora-toolbox:45");
    assert_eq!(rows[0].used_by, ["data", "rust"]);
    assert_eq!(rows[1].title, "alpine:3.21");
    assert_eq!(rows.len(), 2, "an untagged, unused image is left out");
    let with_user = image_rows(&images, &[("cccccccccccccccccccc".into(), "x".into())]);
    assert!(with_user.iter().any(|r| r.title == "cccccccccccc"));
    assert_eq!(short_name("a/b/c:1"), "c:1");
}

mod diagnosis {
    use groves_model::diagnosis::*;
    use proptest::prelude::*;

    fn facts(failure: Failure) -> Facts {
        Facts {
            failure,
            podman_installed: Some(true),
            docker_installed: false,
            subids: Some(true),
            distro: Distro::Debian,
        }
    }

    #[test]
    fn each_condition_is_told_apart_with_its_fix() {
        let f = facts(Failure::NoSocket);
        assert_eq!(classify(&f).condition, Condition::SocketOff);
        assert_eq!(classify(&f).command.as_deref(), Some(SOCKET_COMMAND));
        let none = Facts {
            podman_installed: Some(false),
            ..f.clone()
        };
        let c = classify(&none);
        assert_eq!(
            (c.condition, c.command.as_deref()),
            (Condition::NotInstalled, Some("sudo apt install podman"))
        );
        let docker = Facts {
            docker_installed: true,
            ..none
        };
        assert_eq!(classify(&docker).condition, Condition::DockerOnly);
        let old = facts(Failure::TooOld {
            found: "4.3.1".into(),
            needed: "4.9".into(),
        });
        assert_eq!(classify(&old).condition, Condition::TooOld);
        let subs = Facts {
            subids: Some(false),
            ..facts(Failure::Other("x".into()))
        };
        assert_eq!(classify(&subs).condition, Condition::MissingSubids);
        assert_eq!(classify(&facts(Failure::Other("boom".into()))).text, "boom");
        // Inside a sandbox nothing is known about the binaries: the socket is simply off.
        let sandbox = Facts {
            podman_installed: None,
            ..facts(Failure::NoSocket)
        };
        assert_eq!(classify(&sandbox).condition, Condition::SocketOff);
    }

    #[test]
    fn distributions_and_id_ranges_are_read() {
        assert_eq!(
            Distro::from_os_release("ID=pop\nID_LIKE=\"ubuntu debian\"\n"),
            Distro::Debian
        );
        assert_eq!(Distro::from_os_release("ID=fedora\n"), Distro::Fedora);
        assert_eq!(
            Distro::from_os_release("ID=endeavouros\nID_LIKE=arch\n"),
            Distro::Arch
        );
        assert_eq!(Distro::from_os_release("ID=nixos\n"), Distro::Unknown);
        assert!(has_subid_range(
            "root:1:2\ntest:100000:65536\n",
            "test",
            1000
        ));
        assert!(has_subid_range("1000:100000:65536\n", "test", 1000));
        assert!(!has_subid_range("test:100000:0\nother:1:5\n", "test", 1000));
        assert!(!has_subid_range("", "test", 1000));
    }

    proptest! {
        #[test]
        fn every_fact_set_gets_a_nonempty_title(docker: bool, installed in proptest::option::of(any::<bool>()), subids in proptest::option::of(any::<bool>()), kind in 0u8..3) {
            let failure = match kind { 0 => Failure::NoSocket, 1 => Failure::TooOld { found: "1".into(), needed: "4.9".into() }, _ => Failure::Other("e".into()) };
            let d = classify(&Facts { failure, podman_installed: installed, docker_installed: docker, subids, distro: Distro::Unknown });
            prop_assert!(!d.title.is_empty());
        }
    }
}

mod card_readings {
    use super::*;
    use groves_model::stats::{Memory, MemoryLimit, memory};
    use groves_model::view::{CardInput, Disk, Middle, Updates, card, cpu_limit, memory_limit};
    use std::num::NonZeroU32;

    proptest! {
        #[test]
        fn positive_sample_limit_needs_known_host_memory(mem_usage: u64, mem_limit in 1..=u64::MAX) {
            let sample = ContainerStats { mem_usage, mem_limit, ..Default::default() };
            for total in [None, Some(0)] {
                let reading = memory(&sample, total);
                prop_assert_eq!(reading.used, mem_usage);
                prop_assert_eq!(reading.limit, MemoryLimit::Unknown);
            }
        }

        #[test]
        fn disk_parts_are_independent_and_stopped_cards_hide_live_readings(
            grove in proptest::option::of(any::<u64>()),
            image in proptest::option::of(any::<u64>()),
            running in any::<bool>(),
            cores in 0u32..128,
        ) {
            let def = def("work", true);
            let view = card(&CardInput {
                def: &def,
                state: if running { &State::Running } else { &State::Stopped },
                disk: Disk { grove, image },
                cpu_tenths: Some(0),
                cores: NonZeroU32::new(cores),
                memory: Some(Memory { used: 0, limit: MemoryLimit::Unlimited }),
                updates: Some(Updates { available: 2, checked_ago: 172_800 }),
                progress: None,
                is_default: false,
            });
            let Middle::Stats(stats) = view.middle else { panic!("expected stats") };
            let [disk, cpu, memory, updates] = *stats;
            prop_assert_eq!(disk.value, grove.map(format::bytes).unwrap_or_else(|| "—".into()));
            prop_assert_eq!(disk.sub.contains("image"), image.is_some());
            if let Some(n) = image {
                prop_assert_eq!(disk.sub, format!("{} image", format::bytes(n)));
            }
            prop_assert_eq!(updates.value, "2 available");
            if running {
                prop_assert_eq!(cpu.value, "0%");
                prop_assert_eq!(cpu.sub, match cores {
                    0 => String::new(),
                    1 => "of 1 core".to_owned(),
                    n => format!("of {n} cores"),
                });
                prop_assert_eq!(memory.value, "0 B");
                prop_assert_eq!(updates.sub, "checked 2 days ago");
            } else {
                prop_assert_eq!(cpu.value, "—");
                prop_assert_eq!(cpu.sub, "stopped");
                prop_assert_eq!(memory.value, "—");
                prop_assert!(memory.sub.is_empty());
                prop_assert_eq!(updates.sub, "as of 2 days ago");
                prop_assert_eq!(view.update_count, None);
            }
        }
    }

    #[test]
    fn disk_share_requires_both_parts_and_a_nonzero_total() {
        let share = |grove, image| Disk { grove, image }.share();
        assert_eq!(share(Some(4), None), None);
        assert_eq!(share(None, Some(4)), None);
        assert_eq!(share(Some(0), Some(0)), None);
        assert_eq!(share(Some(0), Some(4)), Some(0.0));
        assert_eq!(share(Some(4), Some(0)), Some(1.0));
        assert_eq!(share(Some(u64::MAX), Some(u64::MAX)), Some(0.5));
    }

    #[test]
    fn detail_limits_do_not_invent_host_totals() {
        for unknown in [None, Some(0)] {
            assert_eq!(cpu_limit(Some(1), unknown), "Limit: 1 core");
            assert_eq!(cpu_limit(Some(4), unknown), "Limit: 4 cores");
            assert_eq!(
                memory_limit(Some(8 << 30), unknown.map(u64::from)),
                "Limit: 8.6 GB"
            );
        }
        assert_eq!(cpu_limit(Some(0), Some(8)), "Limit: —");
        assert_eq!(cpu_limit(Some(1), Some(1)), "Limit: 1 of 1 core");
        assert_eq!(cpu_limit(Some(4), Some(8)), "Limit: 4 of 8 cores");
        assert_eq!(
            memory_limit(Some(1_000), Some(2_000)),
            "Limit: 1 KB of 2 KB"
        );
        assert_eq!(cpu_limit(None, Some(4)), "No limit");
        assert_eq!(memory_limit(None, None), "No limit");
    }
}
