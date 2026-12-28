//! `com.canonical.dbusmenu`: fetching an item's menu and sending clicks back.

use std::collections::HashMap;

use alder_shell_model::tray::{MenuKind, MenuNode, Toggle};
use glib::{Variant, variant::ToVariant};

const IFACE: &str = "com.canonical.dbusmenu";
const TIMEOUT_MS: i32 = 2000;
const MAX_SUBMENU_DEPTH: usize = 4;

/// A fetched menu together with any inline PNG `icon-data` payloads keyed by entry `id`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FetchedMenu {
    pub nodes: Vec<MenuNode>,
    pub icons: HashMap<i32, Vec<u8>>,
}

/// Internal parsed tree preserving `children-display == "submenu"` so lazy submenus receive
/// `AboutToShow` before their children are requested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedNode {
    pub node: MenuNode,
    pub is_submenu: bool,
    pub icon_data: Option<Vec<u8>>,
    pub children: Vec<ParsedNode>,
}

impl ParsedNode {
    fn into_menu_node(self, icons: &mut HashMap<i32, Vec<u8>>) -> MenuNode {
        if let Some(bytes) = self.icon_data
            && !bytes.is_empty()
        {
            icons.insert(self.node.id, bytes);
        }
        let mut node = self.node;
        node.children = self
            .children
            .into_iter()
            .map(|c| c.into_menu_node(icons))
            .collect();
        node
    }
}

/// Parses one `(ia{sv}av)` layout node recursively, preserving `icon-data` PNG bytes and
/// `children-display == "submenu"` markers. Pure: tested without a bus.
pub fn parse_layout(v: &Variant) -> Option<ParsedNode> {
    let id = v.child_value(0).get::<i32>()?;
    let props = v.child_value(1);
    let prop = |key: &str| -> Option<Variant> {
        (0..props.n_children()).find_map(|i| {
            let e = props.child_value(i);
            (e.child_value(0).str() == Some(key)).then(|| {
                let inner = e.child_value(1);
                inner.as_variant().unwrap_or(inner)
            })
        })
    };
    let text = |key: &str| {
        prop(key)
            .and_then(|p| p.str().map(str::to_owned))
            .unwrap_or_default()
    };
    let flag =
        |key: &str, default: bool| prop(key).and_then(|p| p.get::<bool>()).unwrap_or(default);
    let kind = if text("type") == "separator" {
        MenuKind::Separator
    } else {
        MenuKind::Item
    };
    let state = prop("toggle-state")
        .and_then(|p| p.get::<i32>())
        .is_some_and(|s| s == 1);
    let toggle = match text("toggle-type").as_str() {
        "checkmark" => Toggle::Check(state),
        "radio" => Toggle::Radio(state),
        _ => Toggle::None,
    };
    let icon_data = prop("icon-data")
        .and_then(|p| p.get::<Vec<u8>>())
        .filter(|bytes| !bytes.is_empty());
    let is_submenu = text("children-display") == "submenu";
    let kids = v.child_value(2);
    let children: Vec<ParsedNode> = (0..kids.n_children())
        .filter_map(|i| {
            let c = kids.child_value(i);
            parse_layout(&c.as_variant().unwrap_or(c))
        })
        .collect();
    let has_children = !children.is_empty();
    Some(ParsedNode {
        node: MenuNode {
            id,
            kind,
            label: text("label"),
            enabled: flag("enabled", true),
            visible: flag("visible", true),
            toggle,
            icon_name: text("icon-name"),
            children: Vec::new(),
        },
        is_submenu: is_submenu || has_children,
        icon_data,
        children,
    })
}

/// One `(ia{sv}av)` layout node, recursively. Pure: tested without a bus.
#[cfg(test)]
pub fn parse_node(v: &Variant) -> Option<MenuNode> {
    let mut ignored = HashMap::new();
    parse_layout(v).map(|p| p.into_menu_node(&mut ignored))
}

/// Sends `AboutToShow(id)` and returns whether the app says the submenu needs a fresh layout.
async fn about_to_show(conn: &gio::DBusConnection, bus_name: &str, path: &str, id: i32) -> bool {
    match conn
        .call_future(
            Some(bus_name),
            path,
            IFACE,
            "AboutToShow",
            Some(&(id,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
        )
        .await
    {
        Ok(r) => r.child_value(0).get::<bool>().unwrap_or(false),
        Err(e) => {
            tracing::warn!("dbusmenu {bus_name}: AboutToShow({id}): {e}");
            false
        }
    }
}

async fn get_layout(
    conn: &gio::DBusConnection,
    bus_name: &str,
    path: &str,
    parent_id: i32,
) -> Option<ParsedNode> {
    let params = (parent_id, -1i32, Vec::<String>::new()).to_variant();
    match conn
        .call_future(
            Some(bus_name),
            path,
            IFACE,
            "GetLayout",
            Some(&params),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
        )
        .await
    {
        Ok(r) => parse_layout(&r.child_value(1)),
        Err(e) => {
            tracing::warn!("dbusmenu {bus_name}: GetLayout({parent_id}): {e}");
            None
        }
    }
}

/// Walks a path of indices into `nodes` and returns a mutable reference to that node.
fn node_at_mut<'a>(nodes: &'a mut [ParsedNode], path: &[usize]) -> Option<&'a mut ParsedNode> {
    let (&first, rest) = path.split_first()?;
    let mut cur = nodes.get_mut(first)?;
    for &idx in rest {
        cur = cur.children.get_mut(idx)?;
    }
    Some(cur)
}

/// Collects index paths to all submenu nodes at `depth` (0 = direct children of root).
fn submenu_paths_at_depth(nodes: &[ParsedNode], depth: usize) -> Vec<Vec<usize>> {
    fn walk(
        nodes: &[ParsedNode],
        target_depth: usize,
        cur_depth: usize,
        prefix: &mut Vec<usize>,
        out: &mut Vec<Vec<usize>>,
    ) {
        for (i, n) in nodes.iter().enumerate() {
            if !n.node.visible {
                continue;
            }
            prefix.push(i);
            if cur_depth == target_depth {
                if n.is_submenu {
                    out.push(prefix.clone());
                }
            } else if !n.children.is_empty() {
                walk(&n.children, target_depth, cur_depth + 1, prefix, out);
            }
            prefix.pop();
        }
    }
    let mut out = Vec::new();
    let mut prefix = Vec::new();
    walk(nodes, depth, 0, &mut prefix, &mut out);
    out
}

/// The whole menu of an item: the children of the root node (not yet cleaned) plus inline PNG
/// `icon-data` bytes. Sends `AboutToShow` for the root and for every submenu node before reading
/// their children, so apps that populate submenus lazily (Discord, Slack, Steam, 1Password)
/// fill them in.
pub async fn fetch(conn: &gio::DBusConnection, bus_name: &str, path: &str) -> FetchedMenu {
    let _ = about_to_show(conn, bus_name, path, 0).await;
    let Some(mut root) = get_layout(conn, bus_name, path, 0).await else {
        return FetchedMenu::default();
    };
    for depth in 0..MAX_SUBMENU_DEPTH {
        let paths = submenu_paths_at_depth(&root.children, depth);
        if paths.is_empty() {
            break;
        }
        for node_path in paths {
            let Some((id, needs_fill)) = node_at_mut(&mut root.children, &node_path)
                .map(|n| (n.node.id, n.children.is_empty()))
            else {
                continue;
            };
            let need_update = about_to_show(conn, bus_name, path, id).await;
            if (need_update || needs_fill)
                && let Some(sub_root) = get_layout(conn, bus_name, path, id).await
                && let Some(target) = node_at_mut(&mut root.children, &node_path)
            {
                target.children = sub_root.children;
            }
        }
    }
    let mut icons = HashMap::new();
    let nodes = root
        .children
        .into_iter()
        .map(|c| c.into_menu_node(&mut icons))
        .collect();
    FetchedMenu { nodes, icons }
}

/// Tell the app the user chose entry `id`.
pub fn click(conn: &gio::DBusConnection, bus_name: &str, path: &str, id: i32) {
    let now = u32::try_from(glib::monotonic_time() / 1000).unwrap_or(0);
    let params = (id, "clicked", 0i32.to_variant(), now).to_variant();
    conn.call(
        Some(bus_name),
        path,
        IFACE,
        "Event",
        Some(&params),
        None,
        gio::DBusCallFlags::NONE,
        TIMEOUT_MS,
        gio::Cancellable::NONE,
        |r| {
            if let Err(e) = r {
                tracing::warn!("dbusmenu: Event: {e}");
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(entries: &[(&str, Variant)]) -> Variant {
        let items: Vec<Variant> = entries
            .iter()
            .map(|(k, v)| Variant::from_dict_entry(&k.to_variant(), &Variant::from_variant(v)))
            .collect();
        Variant::array_from_iter_with_type(glib::VariantTy::new("{sv}").unwrap(), items)
    }

    fn node(id: i32, props: &[(&str, Variant)], kids: Vec<Variant>) -> Variant {
        let kids: Vec<Variant> = kids.iter().map(Variant::from_variant).collect();
        Variant::tuple_from_iter([
            id.to_variant(),
            dict(props),
            Variant::array_from_iter_with_type(glib::VariantTy::VARIANT, kids),
        ])
    }

    #[test]
    fn parses_a_layout() {
        let tree = node(
            0,
            &[("children-display", "submenu".to_variant())],
            vec![
                node(1, &[("label", "_Open".to_variant())], vec![]),
                node(2, &[("type", "separator".to_variant())], vec![]),
                node(
                    3,
                    &[
                        ("label", "Wi-Fi".to_variant()),
                        ("toggle-type", "checkmark".to_variant()),
                        ("toggle-state", 1i32.to_variant()),
                        ("enabled", false.to_variant()),
                    ],
                    vec![],
                ),
            ],
        );
        let root = parse_node(&tree).unwrap();
        assert_eq!(root.children.len(), 3);
        assert_eq!(root.children[0].label, "_Open");
        assert_eq!(root.children[1].kind, MenuKind::Separator);
        assert_eq!(root.children[2].toggle, Toggle::Check(true));
        assert!(!root.children[2].enabled);
        assert!(root.children[0].enabled && root.children[0].visible);
    }

    #[test]
    fn parses_icon_data_and_lazy_submenus() {
        let png_stub: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let tree = node(
            0,
            &[("children-display", "submenu".to_variant())],
            vec![
                node(
                    10,
                    &[
                        ("label", "Status".to_variant()),
                        ("children-display", "submenu".to_variant()),
                        ("icon-data", png_stub.clone().to_variant()),
                    ],
                    vec![], // Empty until AboutToShow(10) is sent!
                ),
                node(
                    11,
                    &[
                        ("label", "Hidden Sub".to_variant()),
                        ("children-display", "submenu".to_variant()),
                        ("visible", false.to_variant()),
                    ],
                    vec![],
                ),
                node(
                    12,
                    &[
                        ("label", "Quit".to_variant()),
                        ("icon-data", Vec::<u8>::new().to_variant()),
                    ],
                    vec![],
                ),
            ],
        );
        let parsed = parse_layout(&tree).unwrap();
        // Visible lazy submenu at index [0] must be discovered for AboutToShow; hidden one skipped.
        assert_eq!(submenu_paths_at_depth(&parsed.children, 0), vec![vec![0]]);
        assert!(parsed.children[0].is_submenu);
        assert!(!parsed.children[2].is_submenu);

        let mut icons = HashMap::new();
        let menu_root = parsed.into_menu_node(&mut icons);
        assert_eq!(menu_root.children.len(), 3);
        assert_eq!(icons.get(&10), Some(&png_stub));
        assert!(!icons.contains_key(&12), "empty icon-data is ignored");
    }
}
