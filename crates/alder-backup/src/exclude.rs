//! What a backup leaves out. A closed set of named rules and folders the user chose: no patterns,
//! because a pattern nobody can read is how files silently go missing from a backup.
//!
//! Every path here is **relative to Home**: `/` is Home itself and `/.cache` is `~/.cache`.

use std::collections::BTreeSet;
use std::fmt;

use alder_fileops::{EntryKind, Path};

/// One reason to leave something out.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    /// `.cache` in Home and in each grove's home (`/Groves/<name>/.cache`).
    Caches,
    /// Home's Trash (`/.local/share/Trash`).
    Trash,
    /// A folder that marks itself as a cache with a valid `CACHEDIR.TAG` (Cargo's `target/`), and
    /// everything under it.
    TaggedCacheFolders,
    /// Any folder named `node_modules`.
    NodeModules,
    /// Rootless container storage and images (`/.local/share/containers`): rebuilt, not
    /// restored. It is always applied and cannot be removed.
    Containers,
    /// Installed Flatpak apps (`/.local/share/flatpak`), not their data in `/.var/app`.
    FlatpakApps,
    /// A folder the user chose, under Home, or a single file Groves asks to leave out. Everything
    /// under a folder is left out.
    Folder(Path),
}

/// What the caller read about the entry it asks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub kind: EntryKind,
    /// The entry is a folder holding a valid `CACHEDIR.TAG`, or lies under one. The walker
    /// carries it down as it descends, so it is `true` for everything below a tagged folder.
    pub in_tagged_cache: bool,
}

/// Why a rule was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExcludeError {
    /// The rule cannot be removed.
    Required(Rule),
}

impl fmt::Display for ExcludeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExcludeError::Required(r) => write!(f, "{r:?} cannot be removed from the list"),
        }
    }
}

impl std::error::Error for ExcludeError {}

/// The rules in force. [`Rule::Containers`] is always among them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exclusions(BTreeSet<Rule>);

impl Exclusions {
    /// The list a new setup starts with: every named rule.
    pub fn defaults() -> Self {
        Self(
            [
                Rule::Caches,
                Rule::Trash,
                Rule::TaggedCacheFolders,
                Rule::NodeModules,
                Rule::Containers,
                Rule::FlatpakApps,
            ]
            .into_iter()
            .collect(),
        )
    }

    /// Exactly the given rules, and [`Rule::Containers`].
    pub fn from_rules<I: IntoIterator<Item = Rule>>(rules: I) -> Self {
        let mut set: BTreeSet<Rule> = rules.into_iter().collect();
        set.insert(Rule::Containers);
        Self(set)
    }

    pub fn rules(&self) -> impl Iterator<Item = &Rule> {
        self.0.iter()
    }

    pub fn contains(&self, rule: &Rule) -> bool {
        self.0.contains(rule)
    }

    /// Adds a rule; adding one that is there changes nothing.
    pub fn add(&mut self, rule: Rule) {
        self.0.insert(rule);
    }

    /// Removes a rule. [`Rule::Containers`] is refused. Removing one that is not there is not an error.
    pub fn remove(&mut self, rule: &Rule) -> Result<(), ExcludeError> {
        if *rule == Rule::Containers {
            return Err(ExcludeError::Required(Rule::Containers));
        }
        self.0.remove(rule);
        Ok(())
    }
}

impl Default for Exclusions {
    fn default() -> Self {
        Self::defaults()
    }
}

fn names_match(prefix: &[&str], path: &Path) -> bool {
    let want = path.names();
    prefix.len() == want.len() && prefix.iter().zip(want).all(|(a, b)| *a == b.as_str())
}

/// Whether `rule` leaves out the folder whose names are `prefix`.
fn applies(rule: &Rule, prefix: &[&str]) -> bool {
    match rule {
        Rule::Caches => matches!(prefix, [".cache"] | ["Groves", _, ".cache"]),
        Rule::Trash => matches!(prefix, [".local", "share", "Trash"]),
        Rule::NodeModules => matches!(prefix.last(), Some(&"node_modules")),
        Rule::Containers => matches!(prefix, [".local", "share", "containers"]),
        Rule::FlatpakApps => matches!(prefix, [".local", "share", "flatpak"]),
        Rule::Folder(p) => names_match(prefix, p),
        Rule::TaggedCacheFolders => false,
    }
}

/// The rule that leaves `path` out, or `None`. Total and pure.
///
/// A rule that leaves a folder out leaves out everything under it, because each prefix of the
/// path is tried: if `excluded` holds for a folder it holds for every path below it (HB1), as
/// long as the caller's [`Facts::in_tagged_cache`] is inherited downwards. A name rule counts
/// only for a folder; a file called `node_modules` is copied. [`Rule::Containers`] is applied
/// whatever the list says (HB1).
pub fn excluded(exclusions: &Exclusions, path: &Path, facts: &Facts) -> Option<Rule> {
    let names: Vec<&str> = path.names().iter().map(|n| n.as_str()).collect();
    let always = Rule::Containers;
    for k in 1..=names.len() {
        let Some(prefix) = names.get(..k) else {
            continue;
        };
        let whole = k == names.len();
        if whole && facts.kind != EntryKind::Folder {
            // A name rule counts only for a folder; a chosen path is left out whatever it is,
            // so Groves can ask for a file such as its definitions to be left out.
            if exclusions
                .rules()
                .any(|r| matches!(r, Rule::Folder(p) if names_match(prefix, p)))
            {
                return Some(Rule::Folder(path.clone()));
            }
            continue;
        }
        if applies(&always, prefix) {
            return Some(always);
        }
        if let Some(rule) = exclusions.rules().find(|r| applies(r, prefix)) {
            return Some(rule.clone());
        }
    }
    if facts.in_tagged_cache && exclusions.contains(&Rule::TaggedCacheFolders) {
        return Some(Rule::TaggedCacheFolders);
    }
    None
}
