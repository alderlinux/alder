//! The status-notifier tray: which items exist, which are shown, and what an item's menu looks
//! like once cleaned up. Core tier, no I/O: the edge (`alder-tray`) parses D-Bus into these types
//! and draws what they say.
//!
//! Rules (design v3, "Tray chevron"):
//! 1. Items wait behind the chevron; with no visible item the chevron is absent.
//! 2. A `Passive` item is not shown (the protocol's "hide me"); `Active` and `NeedsAttention` are.
//! 3. An item is one (bus name, object path); registering it twice is one item. When a bus name
//!    leaves the bus, all its items go.
//! 4. Items keep the order they registered in.

/// An item's address on the bus.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemKey {
    pub bus_name: String,
    pub path: String,
}

/// The object path an item uses when its registration names only the bus name.
pub const DEFAULT_PATH: &str = "/StatusNotifierItem";

impl ItemKey {
    /// From `RegisterStatusNotifierItem(arg)`, sent by `sender`: Plasma's apps pass their bus
    /// name, libappindicator-style apps pass an object path (the bus name is then the sender),
    /// and some pass `name/path`.
    pub fn from_registration(sender: &str, arg: &str) -> ItemKey {
        if arg.starts_with('/') {
            return ItemKey {
                bus_name: sender.to_owned(),
                path: arg.to_owned(),
            };
        }
        Self::parse_listed(arg)
    }

    /// From the watcher's `RegisteredStatusNotifierItems` entries: `name` or `name/path`.
    pub fn parse_listed(entry: &str) -> ItemKey {
        match entry.split_once('/') {
            Some((name, rest)) => ItemKey {
                bus_name: name.to_owned(),
                path: format!("/{rest}"),
            },
            None => ItemKey {
                bus_name: entry.to_owned(),
                path: DEFAULT_PATH.to_owned(),
            },
        }
    }

    /// The form the watcher lists and signals: the bus name followed by the path.
    pub fn listed(&self) -> String {
        format!("{}{}", self.bus_name, self.path)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Passive,
    Active,
    NeedsAttention,
}

impl Status {
    /// The item's `Status` property; anything unknown is active (shown).
    pub fn parse(s: &str) -> Status {
        match s {
            "Passive" => Status::Passive,
            "NeedsAttention" => Status::NeedsAttention,
            _ => Status::Active,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Tray {
    items: Vec<(ItemKey, Status)>,
}

impl Tray {
    pub fn new() -> Tray {
        Tray::default()
    }

    /// Returns true when the item is new.
    pub fn register(&mut self, key: ItemKey) -> bool {
        if self.items.iter().any(|(k, _)| *k == key) {
            return false;
        }
        self.items.push((key, Status::Active));
        true
    }

    pub fn unregister(&mut self, key: &ItemKey) -> bool {
        let before = self.items.len();
        self.items.retain(|(k, _)| k != key);
        self.items.len() != before
    }

    /// A bus name left the bus: its items are gone. Returns them.
    pub fn owner_vanished(&mut self, bus_name: &str) -> Vec<ItemKey> {
        let gone: Vec<ItemKey> = self
            .items
            .iter()
            .filter(|(k, _)| k.bus_name == bus_name)
            .map(|(k, _)| k.clone())
            .collect();
        self.items.retain(|(k, _)| k.bus_name != bus_name);
        gone
    }

    pub fn set_status(&mut self, key: &ItemKey, status: Status) {
        if let Some(e) = self.items.iter_mut().find(|(k, _)| k == key) {
            e.1 = status;
        }
    }

    pub fn status(&self, key: &ItemKey) -> Option<Status> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, s)| *s)
    }

    /// Every registered item, in registration order (the watcher lists all of them).
    pub fn all(&self) -> Vec<&ItemKey> {
        self.items.iter().map(|(k, _)| k).collect()
    }

    /// The items to show behind the chevron.
    pub fn visible(&self) -> Vec<&ItemKey> {
        self.items
            .iter()
            .filter(|(_, s)| *s != Status::Passive)
            .map(|(k, _)| k)
            .collect()
    }

    /// Whether the taskbar shows the chevron at all.
    pub fn chevron_visible(&self) -> bool {
        self.items.iter().any(|(_, s)| *s != Status::Passive)
    }

    /// Whether any visible item asks for attention (the chevron may tint).
    pub fn needs_attention(&self) -> bool {
        self.items.iter().any(|(_, s)| *s == Status::NeedsAttention)
    }
}

/// How a menu entry is toggled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    None,
    Check(bool),
    Radio(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Item,
    Separator,
}

/// One entry of an item's menu (`com.canonical.dbusmenu`), already parsed by the edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuNode {
    pub id: i32,
    pub kind: MenuKind,
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
    pub toggle: Toggle,
    pub icon_name: String,
    pub children: Vec<MenuNode>,
}

impl MenuNode {
    pub fn separator(id: i32) -> MenuNode {
        MenuNode {
            id,
            kind: MenuKind::Separator,
            label: String::new(),
            enabled: true,
            visible: true,
            toggle: Toggle::None,
            icon_name: String::new(),
            children: Vec::new(),
        }
    }

    pub fn item(id: i32, label: &str) -> MenuNode {
        MenuNode {
            id,
            kind: MenuKind::Item,
            label: label.to_owned(),
            enabled: true,
            visible: true,
            toggle: Toggle::None,
            icon_name: String::new(),
            children: Vec::new(),
        }
    }
}

/// A label without its keyboard-mnemonic underscores: `_File` is `File`, `a__b` is `a_b`.
pub fn strip_mnemonic(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            if chars.peek() == Some(&'_') {
                out.push('_');
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// What the menu shows: invisible entries dropped, mnemonics stripped, and separators only
/// between entries (none first, none last, never two in a row), at every level.
pub fn clean_menu(nodes: Vec<MenuNode>) -> Vec<MenuNode> {
    let mut out: Vec<MenuNode> = Vec::new();
    for mut n in nodes.into_iter().filter(|n| n.visible) {
        n.children = clean_menu(std::mem::take(&mut n.children));
        if n.kind == MenuKind::Separator {
            if out.last().is_none_or(|l| l.kind == MenuKind::Separator) {
                continue;
            }
        } else {
            n.label = strip_mnemonic(&n.label);
        }
        out.push(n);
    }
    while out.last().is_some_and(|l| l.kind == MenuKind::Separator) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, path: &str) -> ItemKey {
        ItemKey {
            bus_name: name.into(),
            path: path.into(),
        }
    }

    #[test]
    fn registration_forms() {
        assert_eq!(
            ItemKey::from_registration(":1.5", "org.kde.StatusNotifierItem-9-1"),
            key("org.kde.StatusNotifierItem-9-1", DEFAULT_PATH)
        );
        assert_eq!(
            ItemKey::from_registration(":1.5", "/org/ayatana/NotificationItem/nm_applet"),
            key(":1.5", "/org/ayatana/NotificationItem/nm_applet")
        );
        assert_eq!(
            ItemKey::from_registration(":1.5", ":1.7/Item"),
            key(":1.7", "/Item")
        );
        let k = key(":1.5", "/a/b");
        assert_eq!(ItemKey::parse_listed(&k.listed()), k);
    }

    #[test]
    fn items_are_unique_ordered_and_leave_with_their_owner() {
        let mut t = Tray::new();
        assert!(!t.chevron_visible());
        assert!(t.register(key(":1.2", "/a")));
        assert!(t.register(key(":1.3", "/b")));
        assert!(!t.register(key(":1.2", "/a")));
        assert!(t.register(key(":1.2", "/c")));
        assert_eq!(t.all().len(), 3);
        assert_eq!(t.owner_vanished(":1.2").len(), 2);
        assert_eq!(t.all(), vec![&key(":1.3", "/b")]);
        assert!(t.unregister(&key(":1.3", "/b")));
        assert!(!t.unregister(&key(":1.3", "/b")));
    }

    #[test]
    fn passive_items_hide_and_the_chevron_follows() {
        let mut t = Tray::new();
        let k = key(":1.2", "/a");
        t.register(k.clone());
        assert!(t.chevron_visible());
        t.set_status(&k, Status::Passive);
        assert!(!t.chevron_visible());
        assert!(t.visible().is_empty());
        assert_eq!(t.all().len(), 1);
        t.set_status(&k, Status::NeedsAttention);
        assert!(t.chevron_visible() && t.needs_attention());
    }

    #[test]
    fn status_strings() {
        assert_eq!(Status::parse("Passive"), Status::Passive);
        assert_eq!(Status::parse("NeedsAttention"), Status::NeedsAttention);
        assert_eq!(Status::parse("Active"), Status::Active);
        assert_eq!(Status::parse("whatever"), Status::Active);
    }

    #[test]
    fn mnemonics() {
        assert_eq!(strip_mnemonic("_Open"), "Open");
        assert_eq!(strip_mnemonic("Save __as"), "Save _as");
        assert_eq!(strip_mnemonic("Quit"), "Quit");
    }

    #[test]
    fn menus_lose_stray_separators_and_hidden_entries() {
        let mut hidden = MenuNode::item(9, "Hidden");
        hidden.visible = false;
        let mut sub = MenuNode::item(5, "_More");
        sub.children = vec![
            MenuNode::separator(6),
            MenuNode::item(7, "Deep"),
            MenuNode::separator(8),
        ];
        let cleaned = clean_menu(vec![
            MenuNode::separator(1),
            MenuNode::item(2, "_Open"),
            MenuNode::separator(3),
            hidden,
            MenuNode::separator(4),
            sub,
            MenuNode::separator(10),
        ]);
        let ids: Vec<i32> = cleaned.iter().map(|n| n.id).collect();
        assert_eq!(ids, [2, 3, 5]);
        assert_eq!(cleaned[0].label, "Open");
        assert_eq!(cleaned[2].label, "More");
        assert_eq!(cleaned[2].children.len(), 1);
    }
}
