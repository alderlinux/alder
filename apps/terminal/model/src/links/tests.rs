use super::*;
use alder_apps::{GroveName, Origin, parse_entry};
use proptest::prelude::*;

fn browser_snapshot() -> Snapshot {
    crate::fixtures::browser_apps()
}

#[test]
fn plain_http_and_https_urls_are_recognised_and_trimmed() {
    let cases = [
        ("https://example.com", "https://example.com"),
        ("http://localhost:1313/", "http://localhost:1313/"),
        (
            "HTTPS://Example.ORG/Path?a=1&b=2#frag",
            "https://Example.ORG/Path?a=1&b=2#frag",
        ),
        (
            "http://127.0.0.1:8080/health",
            "http://127.0.0.1:8080/health",
        ),
        ("http://[::1]:8080/docs", "http://[::1]:8080/docs"),
        ("https://example.com/docs.", "https://example.com/docs"),
        ("https://example.com/docs,", "https://example.com/docs"),
        ("https://example.com/docs);", "https://example.com/docs"),
        ("https://example.com/docs…", "https://example.com/docs"),
        (
            "https://en.wikipedia.org/wiki/Rust_(programming_language)",
            "https://en.wikipedia.org/wiki/Rust_(programming_language)",
        ),
        (
            "https://en.wikipedia.org/wiki/Rust_(programming_language)).",
            "https://en.wikipedia.org/wiki/Rust_(programming_language)",
        ),
    ];
    for (raw, want) in cases {
        let link = recognise_plain(raw).unwrap_or_else(|| panic!("expected {raw} to match"));
        assert_eq!(link.kind(), LinkKind::PlainUrl);
        assert_eq!(link.as_str(), want);
    }
}

#[test]
fn osc8_validates_strictly_without_mutation_and_flags_spoofed_display_text() {
    let link = recognise_osc8("https://evil.example/login").unwrap();
    assert_eq!(link.kind(), LinkKind::Osc8);
    assert_eq!(link.as_str(), "https://evil.example/login");
    assert_eq!(link.display_destination(), "https://evil.example/login");
    assert!(link.display_text_differs(Some("https://trusted.example/login")));
    assert!(link.display_text_differs(Some("Click here")));
    assert!(!link.display_text_differs(Some("https://evil.example/login")));
    assert_eq!(
        link.accessible_label(),
        "Open https://evil.example/login in Browser"
    );

    // OSC 8 never trims trailing characters or accepts whitespace.
    assert!(recognise_osc8("https://example.com ").is_none());
    assert!(recognise_osc8(" https://example.com").is_none());
}

#[test]
fn unsupported_schemes_and_malformed_or_spoofed_targets_fail_closed() {
    let bad = [
        "",
        "file:///etc/passwd",
        "FILE:///home/test/.ssh/id_ed25519",
        "javascript:alert(1)",
        "javascript://example.com/%0aalert(1)",
        "data:text/html,<script>alert(1)</script>",
        "ssh://user@host/bin/sh",
        "ftp://example.com/file",
        "mailto:test@example.com",
        "tel:+123456789",
        "vscode://file/etc/passwd",
        "chrome://settings",
        "about:blank",
        "https://",
        "http:///etc/passwd",
        "https://trusted.example@evil.example/",
        "https://user:pass@evil.example/",
        "https://example.com:0/",
        "https://example.com:65536/",
        "https://example.com:abc/",
        "https://..example.com/",
        "https://-bad.example/",
        "https://bad-.example/",
        "https://[not-ipv6]/",
        "https://[::1/",
        "https://example.com/a b",
        "https://example.com/\x1b[31m",
        "https://example.com/\x07",
        "https://example.com/\n",
        "https://example.com/\0",
        "https://example.com/\u{202E}fdp.exe",
        "https://example.com/\u{2066}hidden",
    ];
    for raw in bad {
        assert!(
            recognise_osc8(raw).is_none(),
            "OSC 8 must reject untrusted target {raw:?}"
        );
        assert!(
            recognise_plain(raw).is_none(),
            "plain URL must reject untrusted target {raw:?}"
        );
    }
    let huge = format!("https://example.com/{}", "a".repeat(MAX_URI_BYTES));
    assert!(recognise_osc8(&huge).is_none());
    assert!(recognise_plain(&huge).is_none());
}

#[test]
fn preview_destination_never_truncates_the_host() {
    let long_path = format!(
        "https://real-destination.example.org/{}",
        "segment/".repeat(40)
    );
    let link = recognise_osc8(&long_path).unwrap();
    let shown = link.display_destination();
    assert!(shown.starts_with("https://real-destination.example.org/"));
    assert!(shown.ends_with('…'));
    assert!(shown.chars().count() <= MAX_PREVIEW_CHARS);
}

#[test]
fn browser_handoff_uses_alder_apps_and_fails_closed_when_unavailable_or_changed() {
    let apps = browser_snapshot();
    let link = recognise_osc8("https://alderlinux.org/docs").unwrap();
    let offer = link.offer(&apps).expect("browser offer");
    assert_eq!(offer.label, OpenLabel::Browser);
    assert_eq!(title(&offer), "Open in Browser");

    let launch = link
        .confirm(&offer, &apps)
        .expect("confirmed browser launch");
    assert_eq!(launch, Launch::OpenUrl(link.url().clone()));

    // Target changed between preview and confirmation -> fails closed.
    let other = recognise_osc8("https://other.example/docs").unwrap();
    assert!(other.confirm(&offer, &apps).is_none());

    // Browser disappeared from catalogue -> fails closed.
    let empty = Snapshot::default();
    assert!(link.offer(&empty).is_none());
    assert!(link.confirm(&offer, &empty).is_none());

    // Editor-only catalogue (no browser) -> fails closed.
    let editor_only = crate::fixtures::path_apps();
    assert!(link.offer(&editor_only).is_none());
    assert!(link.confirm(&offer, &editor_only).is_none());

    // A grove-exported browser is never treated as the host browser.
    let desktop = "[Desktop Entry]\nType=Application\nName=Grove Browser\nExec=browser %u\nMimeType=x-scheme-handler/https;\n";
    let mut grove_browser =
        parse_entry("org.example.GroveBrowser", desktop).expect("valid desktop entry");
    grove_browser.origin = Origin::Grove(GroveName::parse("work").unwrap());
    let grove_only = Snapshot {
        apps: vec![grove_browser],
        ..Default::default()
    };
    assert!(link.offer(&grove_only).is_none());
    assert!(link.confirm(&offer, &grove_only).is_none());
}

proptest! {
    #[test]
    fn recognisers_are_total_and_only_emit_http_or_https(input in "\\PC{0,256}") {
        for link in [recognise_osc8(&input), recognise_plain(&input)].into_iter().flatten() {
            let s = link.as_str();
            prop_assert!(s.starts_with("http://") || s.starts_with("https://"));
            prop_assert!(!s.chars().any(|c| c.is_control() || c.is_whitespace() || is_bidi_control(c)));
            prop_assert!(s.len() <= MAX_URI_BYTES);
            let _ = link.display_destination();
            let _ = link.accessible_label();
        }
    }
}
