//! TM7. One whole token in the reporting pane's namespace, never shell syntax.
use alder_apps::{
    MimeType,
    door::Position,
    open::{self, EntryKind, Launch, Offer, OpenLabel, PathTarget, Snapshot, Step, Target},
};
use groves_core::location::{Location, PathForm, Place, Roots, from_inside, locate, path_text};
use std::path::{Component, Path, PathBuf};

#[cfg(test)]
mod tests;

impl crate::State {
    /// Immutable namespace of the pane, not the selected tab or its title.
    pub fn place(&self, id: crate::PaneId) -> Option<Place> {
        let session = self.tabs.values().find_map(|t| t.root.get(id))?;
        Some(match &session.target {
            crate::Target::Host => Place::Host,
            crate::Target::Grove { name, .. } => Place::Grove(name.clone()),
        })
    }
}

/// A lexical host path. The adapter still has to check the actual entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    path: PathBuf,
    location: Location,
    at: Option<Position>,
}

fn number(s: &str) -> Option<u32> {
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// Recognise `path[:line[:column]]` relative to a known local OSC 7 directory.
/// No quoting, globbing, variables, URI decoding or fallback to Terminal's cwd.
pub fn recognise(text: &str, cwd: &Path, place: &Place, roots: &Roots) -> Option<Reference> {
    if text.len() > 4096
        || cwd.as_os_str().len() > 4096
        || !cwd.is_absolute()
        || cwd.to_str()?.chars().any(char::is_control)
    {
        return None;
    }
    let mut parts = text.split(':');
    let raw = parts.next()?;
    let at = if let Some(line) = parts.next() {
        let column = match parts.next() {
            Some(s) => Some(number(s)?),
            None => None,
        };
        Some(Position::new(number(line)?, column)?)
    } else {
        None
    };
    if parts.next().is_some()
        || raw.contains("//")
        || raw.starts_with('-')
        || !raw.contains(['/', '.'])
        || raw.ends_with(['/', '.'])
    {
        return None;
    }
    let home = match place {
        Place::Host => roots.home.clone(),
        Place::Grove(name) => {
            if from_inside(name, cwd, roots).grove() != Some(name) {
                return None;
            }
            roots.groves.join(name.as_str())
        }
    };
    let (base, name) = match raw.strip_prefix("~/") {
        Some(rest) => (home.as_path(), rest),
        None => (cwd, raw),
    };
    if !name
        .chars()
        .all(|c| c.is_alphanumeric() || "./_+-".contains(c))
    {
        return None;
    }
    let full = base.join(name);
    let mut path = PathBuf::new();
    for c in full.components() {
        match c {
            Component::ParentDir => {
                if (matches!(place, Place::Grove(_)) && path == home) || !path.pop() {
                    return None;
                }
            }
            Component::CurDir => (),
            Component::Prefix(_) => return None,
            Component::RootDir | Component::Normal(_) => path.push(c),
        }
    }
    if !path.is_absolute() || path.file_name().is_none() {
        return None;
    }
    let location = match place {
        Place::Host => locate(&path, roots),
        Place::Grove(grove) => {
            let location = from_inside(grove, &path, roots);
            let host = path_text(&location, roots, place, PathForm::Absolute)?;
            if path != Path::new(&host) {
                return None;
            }
            location
        }
    };
    Some(Reference { path, location, at })
}

impl Reference {
    /// Absolute path for the adapter's entry check.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Pick only the editor, the plain-text handler or Files. Ask for a role
    /// before supplying a MIME type: otherwise a default Editor is deduplicated
    /// into a generic Open offer, whose plan carries no position.
    pub fn offer(&self, kind: EntryKind, apps: &Snapshot) -> Option<Offer> {
        if kind == EntryKind::Folder && self.at.is_some() {
            return None;
        }
        let target = PathTarget {
            path: self.path.clone(),
            location: self.location.clone(),
            kind,
            at: self.at,
            mime: None,
        };
        let roles = open::offers(&Target::Path(target.clone()), apps, &[]);
        if kind == EntryKind::File {
            if let Some(editor) = roles.iter().find(|o| o.label == OpenLabel::Editor) {
                return Some(editor.clone());
            }
            // Ask specifically for the text editor, never a handler inferred from a suffix.
            let text = target.with_mime(MimeType::parse("text/plain").ok()?);
            if let Some(default) = open::offers(&Target::Path(text), apps, &[])
                .into_iter()
                .find(|o| o.label == OpenLabel::Open)
            {
                return Some(default);
            }
        }
        roles
            .into_iter()
            .find(|o| o.label == OpenLabel::ShowInFiles)
    }

    /// Confirm the same offer against fresh evidence. A file handoff must
    /// never start a grove or substitute a different destination or route.
    pub fn confirm(&self, shown: &Offer, kind: EntryKind, apps: &Snapshot) -> Option<Launch> {
        let current = self.offer(kind, apps)?;
        if &current != shown {
            return None;
        }
        let steps = open::plan(&current, apps, &[]).ok()?;
        let [Step::Launch(launch)] = steps.as_slice() else {
            return None;
        };
        Some(launch.clone())
    }
}

/// Words for the actual handoff, not a promise about a generic Open plan.
pub fn title(offer: &Offer) -> String {
    if offer.label == OpenLabel::Editor
        && let Target::Path(path) = &offer.target
        && let Some(at) = path.at
    {
        return format!("{} at line {}", offer.label.text(), at.line);
    }
    if offer.label == OpenLabel::Open {
        return "Open in default text editor".into();
    }
    offer.label.text().into()
}
