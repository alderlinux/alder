//! The pieces of the XDG file formats the adapter reads and writes, as pure functions of text.

/// The desktop-entry id of a file under an `applications` directory: its path below the directory
/// with `/` as `-`, and no `.desktop`. `None` for a file that is not a `.desktop` file.
pub fn entry_id(relative: &str) -> Option<String> {
    relative
        .strip_suffix(".desktop")
        .filter(|s| !s.is_empty())
        .map(|s| s.replace('/', "-"))
}

/// The ids listed for `mime` in a section of a `mimeapps.list` (without `.desktop`), in order.
pub fn listed(text: &str, section: &str, mime: &str) -> Vec<String> {
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name == section;
        } else if in_section
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == mime
        {
            return v
                .split(';')
                .filter_map(|id| id.trim().strip_suffix(".desktop"))
                .map(str::to_owned)
                .collect();
        }
    }
    Vec::new()
}

/// `text` with `mime` set to `id` first in `section`, keeping every other line and the other ids
/// listed for the type. The section is added if absent.
pub fn with_default(text: &str, section: &str, mime: &str, id: &str) -> String {
    let wanted = format!("{id}.desktop");
    let mut ids: Vec<String> = listed(text, section, mime)
        .into_iter()
        .map(|i| format!("{i}.desktop"))
        .filter(|i| *i != wanted)
        .collect();
    ids.insert(0, wanted);
    let line = format!("{mime}={};", ids.join(";"));
    let mut out: Vec<String> = Vec::new();
    let mut in_section = false;
    let mut done = false;
    let mut seen_section = false;
    for l in text.lines() {
        let t = l.trim();
        if let Some(name) = t.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            if in_section && !done {
                out.push(line.clone());
                done = true;
            }
            in_section = name == section;
            seen_section |= in_section;
            out.push(l.to_owned());
        } else if in_section && t.split_once('=').is_some_and(|(k, _)| k.trim() == mime) {
            if !done {
                out.push(line.clone());
                done = true;
            }
        } else {
            out.push(l.to_owned());
        }
    }
    if !done {
        if !seen_section {
            out.push(format!("[{section}]"));
        }
        out.push(line);
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// The ids in an `xdg-terminals.list`: one desktop id per line, `#` comments, and the `+` and `-`
/// prefixes of the newer format stripped. In order.
pub fn terminal_ids(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            l.trim_start_matches(['+', '-'])
                .split(':')
                .next_back()
                .and_then(|id| id.strip_suffix(".desktop"))
        })
        .map(str::to_owned)
        .collect()
}

/// An `Exec` line as an argument vector, with the field codes (`%f`, `%U`, ...) removed and `%%`
/// kept as `%`. Quoting follows the desktop-entry specification (double quotes, backslash escapes
/// inside them).
pub fn exec_argv(exec: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut have = false;
    let mut quoted = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                have = true;
            }
            '\\' if quoted => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            '%' => {
                if chars.next() == Some('%') {
                    cur.push('%');
                    have = true;
                }
            }
            c if c.is_whitespace() && !quoted => {
                if have {
                    args.push(core::mem::take(&mut cur));
                    have = false;
                }
            }
            c => {
                cur.push(c);
                have = true;
            }
        }
    }
    if have {
        args.push(cur);
    }
    args
}

/// Whether the entry's `OnlyShowIn` and `NotShowIn` allow it in a session that is all of
/// `desktops` (the first group only). With no desktops named, nothing is hidden. Total.
#[must_use]
pub fn shown_in(text: &str, desktops: &[String]) -> bool {
    if desktops.is_empty() {
        return true;
    }
    let only = list_of(text, "OnlyShowIn");
    let not = list_of(text, "NotShowIn");
    let any = |names: &[String]| desktops.iter().any(|d| names.iter().any(|n| n == d));
    (only.is_empty() || any(&only)) && !any(&not)
}

fn list_of(text: &str, key: &str) -> Vec<String> {
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
        } else if in_entry
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            return v
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_show_in_and_not_show_in_follow_the_session() {
        let kde = ["KDE".to_owned()];
        let entry = |extra: &str| {
            format!("[Desktop Entry]\nName=A\n{extra}\n[Desktop Action x]\nOnlyShowIn=Never;\n")
        };
        assert!(shown_in(&entry(""), &kde));
        assert!(shown_in(&entry("OnlyShowIn=GNOME;KDE;"), &kde));
        assert!(!shown_in(&entry("OnlyShowIn=GNOME;"), &kde));
        assert!(!shown_in(&entry("NotShowIn=KDE;"), &kde));
        assert!(shown_in(&entry("NotShowIn=GNOME;"), &kde));
        assert!(shown_in(&entry("OnlyShowIn=GNOME;"), &[]));
    }

    #[test]
    fn ids() {
        assert_eq!(
            entry_id("org.example.App.desktop").as_deref(),
            Some("org.example.App")
        );
        assert_eq!(entry_id("kde/app.desktop").as_deref(), Some("kde-app"));
        assert_eq!(entry_id("readme.txt"), None);
        assert_eq!(entry_id(".desktop"), None);
    }

    #[test]
    fn mimeapps_read_and_write() {
        let text = "[Added Associations]\na/b=x.desktop;\n\n[Default Applications]\ntext/plain=old.desktop;other.desktop;\nimage/png=v.desktop;\n";
        assert_eq!(
            listed(text, "Default Applications", "text/plain"),
            ["old", "other"]
        );
        assert!(listed(text, "Default Applications", "a/b").is_empty());
        let out = with_default(text, "Default Applications", "text/plain", "new");
        assert_eq!(
            listed(&out, "Default Applications", "text/plain"),
            ["new", "old", "other"]
        );
        assert_eq!(listed(&out, "Added Associations", "a/b"), ["x"]);
        assert_eq!(listed(&out, "Default Applications", "image/png"), ["v"]);
        // Choosing one already listed moves it first, once.
        let again = with_default(&out, "Default Applications", "text/plain", "other");
        assert_eq!(
            listed(&again, "Default Applications", "text/plain"),
            ["other", "new", "old"]
        );
        // A missing section, and an empty file.
        let fresh = with_default("", "Default Applications", "a/b", "x");
        assert_eq!(fresh, "[Default Applications]\na/b=x.desktop;\n");
        let appended = with_default(
            "[Added Associations]\nq/r=z.desktop;\n",
            "Default Applications",
            "a/b",
            "x",
        );
        assert_eq!(listed(&appended, "Default Applications", "a/b"), ["x"]);
        assert_eq!(listed(&appended, "Added Associations", "q/r"), ["z"]);
    }

    #[test]
    fn terminal_lists() {
        assert_eq!(
            terminal_ids(
                "# a comment\n\n+org.a.Term.desktop\n-bad.desktop\nfoo:org.b.Term.desktop\nnotes\n"
            ),
            ["org.a.Term", "bad", "org.b.Term"]
        );
    }

    #[test]
    fn exec_lines() {
        assert_eq!(exec_argv("editor --new %U"), ["editor", "--new"]);
        assert_eq!(
            exec_argv(r#"env "A B=1" prog 100%% %f"#),
            ["env", "A B=1", "prog", "100%"]
        );
        assert_eq!(exec_argv(r#"prog "say \"hi\"""#), ["prog", r#"say "hi""#]);
        assert!(exec_argv("  %u ").is_empty());
        assert_eq!(exec_argv(r#"prog """#), ["prog", ""]);
    }
}
