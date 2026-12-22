//! GTK's bookmarks file (`~/.config/gtk-3.0/bookmarks`), the one every Open dialog reads, as
//! plain data. One line per bookmark: a `file://` URI, a space and an optional name. Lines that
//! are not local folders (`sftp://...`) are kept in place and written back untouched, so Files
//! never drops a bookmark another program put there.
//!
//! Nothing here reads a file: the edge passes the text in, asks which targets exist, and writes
//! [`BookmarkFile::render`] back. Every edit names its bookmark by URI, never by position, so an
//! edit made against a stale list cannot change the wrong line.

use alder_fileops::{Name, Path};

/// One line of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// As written, e.g. `file:///home/example/Projects`.
    pub uri: String,
    /// The name the person gave it, if any.
    pub label: Option<String>,
}

/// A bookmark to a local folder, as the sidebar shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    /// The line's URI, which names it in every edit.
    pub uri: String,
    /// The folder.
    pub path: Path,
    /// The sidebar's text: the given name, else the folder's own.
    pub title: String,
    /// The given name, to offer in Rename.
    pub label: Option<String>,
    /// The folder is not there (unplugged, moved or deleted). The bookmark stays.
    pub missing: bool,
}

/// The file's lines, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BookmarkFile {
    entries: Vec<Entry>,
}

const SAFE: &[u8] = b"-._~/";

/// `file:///...` for a path, percent-encoded the way GTK writes it.
#[must_use]
pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    if path.is_root() {
        uri.push('/');
    }
    for name in path.names() {
        uri.push('/');
        for byte in name.as_str().bytes() {
            if byte.is_ascii_alphanumeric() || SAFE.contains(&byte) {
                uri.push(char::from(byte));
            } else {
                uri.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    uri
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

/// The local folder a `file://` URI names; `None` for any other scheme or a malformed one.
#[must_use]
pub fn path_of_uri(uri: &str) -> Option<Path> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let mut bytes = Vec::with_capacity(rest.len());
    let mut it = rest.bytes();
    while let Some(b) = it.next() {
        if b == b'%' {
            let high = hex(it.next()?)?;
            let low = hex(it.next()?)?;
            bytes.push(high.checked_mul(16)?.checked_add(low)?);
        } else {
            bytes.push(b);
        }
    }
    Path::parse(&String::from_utf8(bytes).ok()?).ok()
}

fn clean(label: &str) -> Option<String> {
    let flat: String = label
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.trim();
    (!flat.is_empty()).then(|| flat.to_owned())
}

impl BookmarkFile {
    /// Parses the file; blank lines are dropped, as GTK ignores them.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let entries = text
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                if line.is_empty() {
                    return None;
                }
                let (uri, label) = line.split_once(' ').unwrap_or((line, ""));
                Some(Entry {
                    uri: uri.to_owned(),
                    label: clean(label),
                })
            })
            .collect();
        Self { entries }
    }

    /// The text to write.
    #[must_use]
    pub fn render(&self) -> String {
        let mut text = String::new();
        for entry in &self.entries {
            text.push_str(&entry.uri);
            if let Some(label) = &entry.label {
                text.push(' ');
                text.push_str(label);
            }
            text.push('\n');
        }
        text
    }

    /// Every line, local or not.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The bookmarks to local folders in file order. `exists` is the edge's answer for a folder.
    pub fn resolve(&self, exists: impl Fn(&Path) -> bool) -> Vec<Bookmark> {
        self.entries
            .iter()
            .filter_map(|entry| {
                let path = path_of_uri(&entry.uri)?;
                let title = entry.label.clone().unwrap_or_else(|| {
                    path.name()
                        .map_or_else(|| "File System".to_owned(), Name::to_string)
                });
                Some(Bookmark {
                    uri: entry.uri.clone(),
                    missing: !exists(&path),
                    path,
                    title,
                    label: entry.label.clone(),
                })
            })
            .collect()
    }

    /// Whether a line for this folder is there.
    #[must_use]
    pub fn contains(&self, path: &Path) -> bool {
        self.entries
            .iter()
            .any(|e| path_of_uri(&e.uri).as_ref() == Some(path))
    }

    /// Adds the folder at the end unless it is already there. Returns whether it changed.
    pub fn add(&mut self, path: &Path) -> bool {
        if self.contains(path) {
            return false;
        }
        self.entries.push(Entry {
            uri: file_uri(path),
            label: None,
        });
        true
    }

    /// Removes the line with this URI. Returns whether there was one.
    pub fn remove(&mut self, uri: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.uri != uri);
        self.entries.len() != before
    }

    /// Removes every line for this folder, however its URI is spelled.
    pub fn remove_path(&mut self, path: &Path) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|e| path_of_uri(&e.uri).as_ref() != Some(path));
        self.entries.len() != before
    }

    /// Names a bookmark; an empty name goes back to the folder's own. Returns whether it changed.
    pub fn rename(&mut self, uri: &str, label: &str) -> bool {
        let label = clean(label);
        match self.entries.iter_mut().find(|e| e.uri == uri) {
            Some(e) if e.label != label => {
                e.label = label;
                true
            }
            _ => false,
        }
    }

    /// Moves a bookmark past the nearest local one above (`up`) or below it; lines Files does
    /// not show are never swapped with, so every press is visible. Returns whether it moved.
    pub fn move_by(&mut self, uri: &str, up: bool) -> bool {
        let Some(at) = self.entries.iter().position(|e| e.uri == uri) else {
            return false;
        };
        let local = |e: &Entry| path_of_uri(&e.uri).is_some();
        let other = if up {
            self.entries.iter().take(at).rposition(local)
        } else {
            at.checked_add(1).and_then(|from| {
                self.entries
                    .iter()
                    .skip(from)
                    .position(local)
                    .and_then(|i| i.checked_add(from))
            })
        };
        match other {
            Some(other) => {
                self.entries.swap(at, other);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(text: &str) -> Path {
        Path::parse(text).unwrap_or_default()
    }

    const FILE: &str = "file:///home/example/Projects\n\
        sftp://pi.local/backups Pi\n\
        file:///home/example/My%20Stuff Stuff of mine\n\
        file:///mnt/stick\n";

    #[test]
    fn round_trip_keeps_every_line_and_the_unknown_ones() {
        assert_eq!(BookmarkFile::parse(FILE).render(), FILE);
    }

    #[test]
    fn titles_and_local_folders() {
        let list = BookmarkFile::parse(FILE).resolve(|_| true);
        let titles: Vec<_> = list.iter().map(|b| b.title.as_str()).collect();
        assert_eq!(titles, ["Projects", "Stuff of mine", "stick"]);
        assert_eq!(list[1].path, p("/home/example/My Stuff"));
    }

    #[test]
    fn a_missing_target_stays_and_says_so() {
        let list = BookmarkFile::parse(FILE).resolve(|path| path != &p("/mnt/stick"));
        assert_eq!(list.len(), 3);
        assert_eq!(
            list.iter().map(|b| b.missing).collect::<Vec<_>>(),
            [false, false, true]
        );
    }

    #[test]
    fn add_encodes_and_does_not_duplicate() {
        let mut file = BookmarkFile::default();
        assert!(file.add(&p("/home/example/My Stuff/é")));
        assert!(!file.add(&p("/home/example/My Stuff/é")));
        assert_eq!(file.render(), "file:///home/example/My%20Stuff/%C3%A9\n");
        assert_eq!(
            path_of_uri("file:///home/example/My%20Stuff/%C3%A9"),
            Some(p("/home/example/My Stuff/é"))
        );
    }

    #[test]
    fn remove_stays_removed() {
        let mut file = BookmarkFile::parse(FILE);
        assert!(file.remove("file:///home/example/Projects"));
        assert!(!file.remove("file:///home/example/Projects"));
        let again = BookmarkFile::parse(&file.render());
        assert!(!again.contains(&p("/home/example/Projects")));
        assert_eq!(again.entries().len(), 3);
    }

    #[test]
    fn rename_and_clear() {
        let mut file = BookmarkFile::parse(FILE);
        let uri = "file:///mnt/stick";
        assert!(file.rename(uri, "  Kingston \n"));
        assert!(file.render().contains("file:///mnt/stick Kingston\n"));
        assert!(file.rename(uri, "   "));
        assert!(file.render().ends_with("file:///mnt/stick\n"));
        assert!(!file.rename("file:///nope", "x"));
    }

    #[test]
    fn reorder_skips_lines_it_does_not_show() {
        let mut file = BookmarkFile::parse(FILE);
        assert!(file.move_by("file:///mnt/stick", true));
        let order: Vec<_> = file.entries().iter().map(|e| e.uri.as_str()).collect();
        assert_eq!(
            order,
            [
                "file:///home/example/Projects",
                "sftp://pi.local/backups",
                "file:///mnt/stick",
                "file:///home/example/My%20Stuff"
            ]
        );
        assert!(!file.move_by("file:///home/example/Projects", true));
        assert!(file.move_by("file:///home/example/Projects", false));
        assert!(!file.move_by("file:///gone", true));
    }

    #[test]
    fn malformed_uris_are_not_folders() {
        for uri in [
            "file://relative",
            "file:///a/%zz",
            "file:///a/%2",
            "http://x/",
            "file:///a/../b",
        ] {
            assert_eq!(path_of_uri(uri), None, "{uri}");
        }
        assert_eq!(path_of_uri("file:///"), Some(Path::root()));
        assert_eq!(file_uri(&Path::root()), "file:///");
    }

    proptest::proptest! {
        #[test]
        fn any_name_survives_encoding(names in proptest::collection::vec("[^/\0]{1,12}", 1..5)) {
            let mut path = Path::root();
            for n in &names {
                if let Ok(name) = Name::new(n) {
                    path = path.join(&name);
                }
            }
            proptest::prop_assert_eq!(path_of_uri(&file_uri(&path)), Some(path));
        }

        #[test]
        fn render_then_parse_is_stable(text in "(file:///[a-z]{1,5}( [a-z ]{0,5})?\n){0,6}") {
            let once = BookmarkFile::parse(&text);
            proptest::prop_assert_eq!(BookmarkFile::parse(&once.render()), once);
        }
    }
}
