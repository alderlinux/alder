//! `com.canonical.dbusmenu`: fetching an item's menu and sending clicks back.

use alder_shell_model::tray::{MenuKind, MenuNode, Toggle};
use glib::{Variant, variant::ToVariant};

const IFACE: &str = "com.canonical.dbusmenu";
const TIMEOUT_MS: i32 = 2000;

/// One `(ia{sv}av)` layout node, recursively. Pure: tested without a bus.
pub fn parse_node(v: &Variant) -> Option<MenuNode> {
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
    let kids = v.child_value(2);
    let children = (0..kids.n_children())
        .filter_map(|i| {
            let c = kids.child_value(i);
            parse_node(&c.as_variant().unwrap_or(c))
        })
        .collect();
    Some(MenuNode {
        id,
        kind,
        label: text("label"),
        enabled: flag("enabled", true),
        visible: flag("visible", true),
        toggle,
        icon_name: text("icon-name"),
        children,
    })
}

/// The whole menu of an item: the children of the root node, parsed (not yet cleaned).
pub async fn fetch(conn: &gio::DBusConnection, bus_name: &str, path: &str) -> Vec<MenuNode> {
    // Many menus fill themselves in when about to be shown; the answer does not matter.
    if let Err(e) = conn
        .call_future(
            Some(bus_name),
            path,
            IFACE,
            "AboutToShow",
            Some(&(0i32,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
        )
        .await
    {
        tracing::warn!("dbusmenu {bus_name}: AboutToShow: {e}");
    }
    let params = (0i32, -1i32, Vec::<String>::new()).to_variant();
    let reply = conn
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
        .await;
    match reply {
        Ok(r) => parse_node(&r.child_value(1))
            .map(|root| root.children)
            .unwrap_or_default(),
        Err(e) => {
            tracing::warn!("dbusmenu {bus_name}: GetLayout: {e}");
            Vec::new()
        }
    }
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
}
