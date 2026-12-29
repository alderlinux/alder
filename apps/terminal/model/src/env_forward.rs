//! Safe environment-forwarding policy for `alder-terminal -- COMMAND` (#1190).
//!
//! When a second `alder-terminal -- COMMAND` (or `xdg-terminal-exec`) hands its command to the
//! primary resident `alder-terminal` instance over the session bus, the caller's `PATH` and safe
//! user/tool variables (for example `FOO=1 xdg-terminal-exec cmd`) must reach the spawned command
//! so execution matches running the command directly.
//!
//! Ordinary non-command launches (new tabs, splits, `--place` doors) do **not** use this module
//! and continue to inherit the primary session's environment unchanged.
//!
//! # Security policy
//!
//! Every forwarded entry is validated and filtered on **both** the sending process and the
//! receiving primary instance (never trusting a D-Bus peer):
//!
//! 1. **Key syntax**: must be non-empty, at most [`MAX_KEY_BYTES`] bytes, and match the POSIX
//!    identifier grammar `[A-Za-z_][A-Za-z0-9_]*` (ASCII only). This rejects empty keys, `=`,
//!    NUL bytes, whitespace, control characters, and exported bash functions (`BASH_FUNC_*%%`).
//! 2. **Value safety**: must not contain NUL (`\0`) bytes.
//! 3. **Explicit denylist** (never forwarded):
//!    - **Dynamic linker, C library, allocator, and sanitizer injection** (`glibc` `unsecvars`
//!      plus loader/preload hooks):
//!      - Prefixes: `LD_`, `DYLD_`, `PRELOAD`, `MALLOC_`, `GLIBC_`, `ASAN_`, `UBSAN_`, `TSAN_`,
//!        `MSAN_`, `LSAN_`, `HWASAN_`.
//!      - Exact: `GCONV_PATH`, `GETCONF_DIR`, `HOSTALIASES`, `LOCALDOMAIN`, `LOCPATH`,
//!        `NIS_PATH`, `NLSPATH`, `RES_OPTIONS`, `RESOLV_HOST_CONF`, `TZDIR`, `TMPDIR`.
//!    - **Shell execution and startup hijack**:
//!      - Prefixes: `BASH_FUNC_`.
//!      - Exact: `BASH_ENV`, `ENV`, `CDPATH`, `GLOBIGNORE`, `IFS`, `PS4`, `SHELLOPTS`,
//!        `BASHOPTS`, `PROMPT_COMMAND`, `ZDOTDIR`, `FPATH`.
//!    - **Host session, bus, display, toolkit, and terminal plumbing** owned by the primary
//!      resident session:
//!      - Prefixes: `GTK_`, `GTK3_`, `GDK_`, `GSK_`, `GIO_`, `GLIB_`, `GSETTINGS_`, `G_MODULE_`,
//!        `G_MESSAGES_`, `WAYLAND_`.
//!      - Exact: `G_DEBUG`, `G_SLICE`, `DBUS_SESSION_BUS_ADDRESS`, `DBUS_SYSTEM_BUS_ADDRESS`,
//!        `DBUS_STARTER_ADDRESS`, `DBUS_STARTER_BUS_TYPE`, `DISPLAY`, `XAUTHORITY`,
//!        `XDG_RUNTIME_DIR`, `XDG_SESSION_ID`, `XDG_SEAT`, `XDG_VTNR`, `XDG_ACTIVATION_TOKEN`,
//!        `DESKTOP_STARTUP_ID`, `TERM`, `COLORTERM`, `VTE_VERSION`, `SHLVL`, `PWD`, `OLDPWD`,
//!        `_`.
//! 4. **Resource caps**:
//!    - Single entry (`key.len() + 1 + value.len()`) capped at [`MAX_ENTRY_BYTES`] (32 KiB).
//!    - Total entries capped at [`MAX_ENTRIES`] (256).
//!    - Total bytes capped at [`MAX_TOTAL_BYTES`] (64 KiB).
//!    - Duplicate keys are deduplicated (last valid value wins). `PATH` is always prioritized
//!      first so a noisy caller environment cannot evict `PATH` when hitting the cap.
//! 5. **No secret logging**: callers must never log forwarded environment values.

use std::collections::BTreeMap;

/// Maximum byte length of a forwarded environment variable name.
pub const MAX_KEY_BYTES: usize = 256;
/// Maximum byte length of one `KEY=VALUE` entry (counting the `=` separator).
pub const MAX_ENTRY_BYTES: usize = 32 * 1024;
/// Maximum number of forwarded environment entries.
pub const MAX_ENTRIES: usize = 256;
/// Maximum combined byte length of all forwarded `KEY=VALUE` entries.
pub const MAX_TOTAL_BYTES: usize = 64 * 1024;

const DENIED_PREFIXES: &[&str] = &[
    // Dynamic linker, libc, allocator, and sanitizer injection.
    "LD_",
    "DYLD_",
    "PRELOAD",
    "MALLOC_",
    "GLIBC_",
    "ASAN_",
    "UBSAN_",
    "TSAN_",
    "MSAN_",
    "LSAN_",
    "HWASAN_",
    // Shell function export hijack.
    "BASH_FUNC_",
    // GTK / GLib / Wayland toolkit plumbing owned by the primary session.
    "GTK_",
    "GTK3_",
    "GDK_",
    "GSK_",
    "GIO_",
    "GLIB_",
    "GSETTINGS_",
    "G_MODULE_",
    "G_MESSAGES_",
    "WAYLAND_",
];

const DENIED_EXACT: &[&str] = &[
    // glibc unsecvars / resolver / locale / temp redirection.
    "GCONV_PATH",
    "GETCONF_DIR",
    "HOSTALIASES",
    "LOCALDOMAIN",
    "LOCPATH",
    "NIS_PATH",
    "NLSPATH",
    "RES_OPTIONS",
    "RESOLV_HOST_CONF",
    "TZDIR",
    "TMPDIR",
    // Shell startup and parsing hijack.
    "BASH_ENV",
    "ENV",
    "CDPATH",
    "GLOBIGNORE",
    "IFS",
    "PS4",
    "SHELLOPTS",
    "BASHOPTS",
    "PROMPT_COMMAND",
    "ZDOTDIR",
    "FPATH",
    // GLib debugging / session bus / display / XDG session / VTE internals.
    "G_DEBUG",
    "G_SLICE",
    "DBUS_SESSION_BUS_ADDRESS",
    "DBUS_SYSTEM_BUS_ADDRESS",
    "DBUS_STARTER_ADDRESS",
    "DBUS_STARTER_BUS_TYPE",
    "DISPLAY",
    "XAUTHORITY",
    "XDG_RUNTIME_DIR",
    "XDG_SESSION_ID",
    "XDG_SEAT",
    "XDG_VTNR",
    "XDG_ACTIVATION_TOKEN",
    "DESKTOP_STARTUP_ID",
    "TERM",
    "COLORTERM",
    "VTE_VERSION",
    "SHLVL",
    "PWD",
    "OLDPWD",
    "_",
];

/// Whether `key` is a valid ASCII POSIX environment variable name within [`MAX_KEY_BYTES`].
#[must_use]
pub fn is_valid_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_KEY_BYTES {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Whether `key` is explicitly denied from forwarding by the security policy.
#[must_use]
pub fn is_denied_key(key: &str) -> bool {
    DENIED_EXACT.contains(&key) || DENIED_PREFIXES.iter().any(|prefix| key.starts_with(prefix))
}

/// Byte cost of one `KEY=VALUE` entry.
#[must_use]
pub const fn entry_bytes(key: &str, value: &str) -> usize {
    key.len().saturating_add(1).saturating_add(value.len())
}

/// Whether `(key, value)` passes key syntax, denylist, NUL-byte, and per-entry size checks.
#[must_use]
pub fn is_allowed_entry(key: &str, value: &str) -> bool {
    is_valid_key(key)
        && !is_denied_key(key)
        && !value.contains('\0')
        && entry_bytes(key, value) <= MAX_ENTRY_BYTES
}

/// Filter, deduplicate, order, and cap a caller's environment for `alder-terminal -- COMMAND`.
///
/// `PATH`, when present and valid, is always emitted first so hitting [`MAX_ENTRIES`] or
/// [`MAX_TOTAL_BYTES`] cannot drop the caller's executable search path. Remaining allowed entries
/// follow in deterministic lexicographical key order.
#[must_use]
pub fn filter<I, K, V>(entries: I) -> Vec<(String, String)>
where
    I: IntoIterator<Item = (K, V)>,
    K: Into<String>,
    V: Into<String>,
{
    let mut accepted = BTreeMap::new();
    for (raw_key, raw_value) in entries {
        let key = raw_key.into();
        let value = raw_value.into();
        if is_allowed_entry(&key, &value) {
            accepted.insert(key, value);
        }
    }

    let mut out = Vec::with_capacity(accepted.len().min(MAX_ENTRIES));
    let mut total_bytes: usize = 0;

    if let Some(path_value) = accepted.remove("PATH") {
        let cost = entry_bytes("PATH", &path_value);
        if cost <= MAX_TOTAL_BYTES {
            total_bytes = cost;
            out.push(("PATH".to_owned(), path_value));
        }
    }

    for (key, value) in accepted {
        if out.len() >= MAX_ENTRIES {
            break;
        }
        let cost = entry_bytes(&key, &value);
        if total_bytes.saturating_add(cost) > MAX_TOTAL_BYTES {
            continue;
        }
        total_bytes = total_bytes.saturating_add(cost);
        out.push((key, value));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwards_path_and_safe_user_and_tool_variables() {
        let filtered = filter([
            ("FOO", "1"),
            ("PATH", "/custom/bin:/usr/bin"),
            ("RUST_LOG", "debug"),
            ("NO_COLOR", "1"),
            ("EDITOR", "hx"),
            ("VIRTUAL_ENV", "/home/user/.venv"),
            ("EMPTY_VAL", ""),
        ]);
        assert_eq!(
            filtered,
            vec![
                ("PATH".into(), "/custom/bin:/usr/bin".into()),
                ("EDITOR".into(), "hx".into()),
                ("EMPTY_VAL".into(), "".into()),
                ("FOO".into(), "1".into()),
                ("NO_COLOR".into(), "1".into()),
                ("RUST_LOG".into(), "debug".into()),
                ("VIRTUAL_ENV".into(), "/home/user/.venv".into()),
            ]
        );
    }

    #[test]
    fn denies_loader_glibc_shell_and_session_variables() {
        let denied = [
            ("LD_PRELOAD", "/tmp/evil.so"),
            ("LD_LIBRARY_PATH", "/tmp/lib"),
            ("LD_AUDIT", "/tmp/audit.so"),
            ("DYLD_INSERT_LIBRARIES", "/tmp/evil.dylib"),
            ("PRELOAD_LIBS", "/tmp/evil.so"),
            ("MALLOC_CHECK_", "3"),
            ("GLIBC_TUNABLES", "glibc.malloc.check=1"),
            ("ASAN_OPTIONS", "detect_leaks=0"),
            ("GCONV_PATH", "/tmp/gconv"),
            ("GETCONF_DIR", "/tmp/getconf"),
            ("HOSTALIASES", "/tmp/hosts"),
            ("LOCALDOMAIN", "evil.example"),
            ("LOCPATH", "/tmp/loc"),
            ("NIS_PATH", "/tmp/nis"),
            ("NLSPATH", "/tmp/nls"),
            ("RES_OPTIONS", "ndots:5"),
            ("RESOLV_HOST_CONF", "/tmp/resolv"),
            ("TZDIR", "/tmp/tz"),
            ("TMPDIR", "/tmp/attacker"),
            ("BASH_ENV", "/tmp/inject.sh"),
            ("ENV", "/tmp/inject.sh"),
            ("CDPATH", "/tmp"),
            ("GLOBIGNORE", "*"),
            ("IFS", ":"),
            ("PS4", "$(id)"),
            ("SHELLOPTS", "xtrace"),
            ("BASHOPTS", "extglob"),
            ("PROMPT_COMMAND", "id"),
            ("ZDOTDIR", "/tmp/zsh"),
            ("FPATH", "/tmp/fpath"),
            ("BASH_FUNC_foo", "() { id; }"),
            ("GTK_MODULES", "evil"),
            ("GTK3_MODULES", "evil"),
            ("GDK_PIXBUF_MODULE_FILE", "/tmp/loaders"),
            ("GIO_EXTRA_MODULES", "/tmp/gio"),
            ("GLIB_FORCE_POSIX_SPAWN", "1"),
            ("GSETTINGS_SCHEMA_DIR", "/tmp/schemas"),
            ("G_MODULE_SUFFIX", "so"),
            ("G_DEBUG", "fatal-warnings"),
            ("WAYLAND_DISPLAY", "wayland-99"),
            ("DISPLAY", ":99"),
            ("XAUTHORITY", "/tmp/xauth"),
            ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/tmp/fake"),
            ("XDG_RUNTIME_DIR", "/tmp/rt"),
            ("TERM", "dumb"),
            ("VTE_VERSION", "9999"),
            ("PWD", "/tmp"),
            ("OLDPWD", "/"),
            ("SHLVL", "9"),
            ("_", "/usr/bin/env"),
        ];
        let mut input: Vec<(&str, &str)> = denied.to_vec();
        input.push(("SAFE_FLAG", "yes"));
        let filtered = filter(input);
        assert_eq!(filtered, vec![("SAFE_FLAG".into(), "yes".into())]);
    }

    #[test]
    fn rejects_invalid_keys_and_nul_bytes() {
        let filtered = filter([
            ("", "empty-key"),
            ("1STARTS_WITH_DIGIT", "no"),
            ("HAS=EQUALS", "no"),
            ("HAS SPACE", "no"),
            ("HAS-DASH", "no"),
            ("BASH_FUNC_x%%", "() { :; }"),
            ("KEY\0NUL", "val"),
            ("NON_ASCII_É", "val"),
            ("VAL_WITH_NUL", "abc\0def"),
            ("GOOD_KEY_1", "ok"),
        ]);
        assert_eq!(filtered, vec![("GOOD_KEY_1".into(), "ok".into())]);
        assert!(!is_valid_key(&"A".repeat(MAX_KEY_BYTES + 1)));
        assert!(is_valid_key(&"A".repeat(MAX_KEY_BYTES)));
    }

    #[test]
    fn enforces_entry_count_and_total_byte_caps_while_keeping_path() {
        // Oversized single entry is dropped.
        let huge = "x".repeat(MAX_ENTRY_BYTES);
        let filtered = filter([("HUGE", huge.as_str()), ("OK", "1")]);
        assert_eq!(filtered, vec![("OK".into(), "1".into())]);

        // More than MAX_ENTRIES: PATH is always kept first, total capped at MAX_ENTRIES.
        let mut many: Vec<(String, String)> = (0..(MAX_ENTRIES + 40))
            .map(|i| (format!("VAR_{i:04}"), "v".to_owned()))
            .collect();
        many.push(("PATH".to_owned(), "/my/bin:/usr/bin".to_owned()));
        let capped = filter(many);
        assert_eq!(capped.len(), MAX_ENTRIES);
        assert_eq!(capped[0], ("PATH".into(), "/my/bin:/usr/bin".into()));

        // Total bytes capped at MAX_TOTAL_BYTES.
        let big_val = "y".repeat(20 * 1024);
        let byte_capped = filter([
            ("A_BIG", big_val.as_str()),
            ("B_BIG", big_val.as_str()),
            ("C_BIG", big_val.as_str()),
            ("D_BIG", big_val.as_str()),
            ("SMALL", "ok"),
        ]);
        let total: usize = byte_capped.iter().map(|(k, v)| entry_bytes(k, v)).sum();
        assert!(total <= MAX_TOTAL_BYTES);
        assert!(byte_capped.iter().any(|(k, _)| k == "SMALL"));
        assert!(byte_capped.len() < 5);
    }

    #[test]
    fn deduplicates_keys_with_last_valid_value_winning() {
        let filtered = filter([("FOO", "first"), ("FOO", "second"), ("FOO", "bad\0val")]);
        assert_eq!(filtered, vec![("FOO".into(), "second".into())]);
    }
}
