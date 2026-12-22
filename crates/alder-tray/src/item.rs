//! One `org.kde.StatusNotifierItem`: its properties, its change signals and the calls the bar
//! makes on it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use alder_shell_model::tray::{ItemKey, MenuNode, Status};
use glib::{Variant, variant::ToVariant};

use crate::menu;

const IFACE: &str = "org.kde.StatusNotifierItem";
const TIMEOUT_MS: i32 = 2000;

/// What an item calls when its status changes.
pub type Changed = Rc<dyn Fn(&ItemKey, Status)>;

/// A picture sent as pixels: ARGB32 in network byte order, as the protocol defines it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixmap {
    pub width: i32,
    pub height: i32,
    pub argb: Vec<u8>,
}

/// Where an item's picture comes from, in the order to try: the theme name (searching
/// `theme_path` too), then the pixels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Icon {
    pub name: String,
    pub theme_path: String,
    pub pixmap: Option<Pixmap>,
}

#[derive(Clone, Debug)]
pub struct ItemData {
    pub id: String,
    pub title: String,
    pub status: Status,
    /// The picture to draw now: the attention icon while the item needs attention and has one.
    pub icon: Icon,
    pub menu_path: Option<String>,
    /// The item has no activation of its own: a left click opens its menu.
    pub item_is_menu: bool,
}

pub struct Item {
    conn: gio::DBusConnection,
    key: ItemKey,
    data: RefCell<ItemData>,
}

fn pixmap_of(v: &Variant) -> Option<Pixmap> {
    // `a(iiay)`: take the largest.
    v.get::<Vec<(i32, i32, Vec<u8>)>>()?
        .into_iter()
        .filter(|(w, h, px)| {
            *w > 0
                && *h > 0
                && usize::try_from(w.saturating_mul(*h))
                    .is_ok_and(|n| px.len() >= n.saturating_mul(4))
        })
        .max_by_key(|(w, h, _)| w.saturating_mul(*h))
        .map(|(width, height, argb)| Pixmap {
            width,
            height,
            argb,
        })
}

/// Build the item's data from a `GetAll` dictionary. Pure: tested without a bus.
pub fn parse_properties(props: &HashMap<String, Variant>) -> ItemData {
    let text = |k: &str| {
        props
            .get(k)
            .and_then(|v| v.str().map(str::to_owned))
            .unwrap_or_default()
    };
    let status = Status::parse(&text("Status"));
    let attention = status == Status::NeedsAttention
        && (!text("AttentionIconName").is_empty() || props.contains_key("AttentionIconPixmap"));
    let (name, pixmap) = if attention {
        ("AttentionIconName", "AttentionIconPixmap")
    } else {
        ("IconName", "IconPixmap")
    };
    let menu_path = props
        .get("Menu")
        .and_then(|v| v.str().map(str::to_owned))
        .filter(|p| p.starts_with('/') && p != "/NO_DMENU");
    ItemData {
        id: text("Id"),
        title: text("Title"),
        status,
        icon: Icon {
            name: text(name),
            theme_path: text("IconThemePath"),
            pixmap: props.get(pixmap).and_then(pixmap_of),
        },
        menu_path,
        item_is_menu: props
            .get("ItemIsMenu")
            .and_then(|v| v.get::<bool>())
            .unwrap_or(false),
    }
}

impl Item {
    /// Read the item and keep it fresh: `changed` runs after every property refresh.
    pub async fn connect(
        conn: &gio::DBusConnection,
        key: ItemKey,
        changed: Changed,
    ) -> Option<Rc<Item>> {
        let data = Self::read(conn, &key).await?;
        let item = Rc::new(Item {
            conn: conn.clone(),
            key: key.clone(),
            data: RefCell::new(data),
        });
        for signal in [
            "NewIcon",
            "NewAttentionIcon",
            "NewOverlayIcon",
            "NewTitle",
            "NewStatus",
            "NewToolTip",
        ] {
            let (weak, changed) = (Rc::downgrade(&item), changed.clone());
            let subscription = conn.subscribe_to_signal(
                Some(&key.bus_name),
                Some(IFACE),
                Some(signal),
                Some(&key.path),
                None,
                gio::DBusSignalFlags::NONE,
                move |_| {
                    let (weak, changed) = (weak.clone(), changed.clone());
                    glib::spawn_future_local(async move {
                        let Some(item) = weak.upgrade() else { return };
                        if let Some(d) = Self::read(&item.conn, &item.key).await {
                            let status = d.status;
                            *item.data.borrow_mut() = d;
                            changed(&item.key, status);
                        }
                    });
                },
            );
            // Held for the life of the process.
            std::mem::forget(subscription);
        }
        Some(item)
    }

    async fn read(conn: &gio::DBusConnection, key: &ItemKey) -> Option<ItemData> {
        let reply = conn
            .call_future(
                Some(&key.bus_name),
                &key.path,
                "org.freedesktop.DBus.Properties",
                "GetAll",
                Some(&(IFACE,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
            )
            .await;
        match reply {
            Ok(r) => Some(parse_properties(&r.get::<(HashMap<String, Variant>,)>()?.0)),
            Err(e) => {
                tracing::warn!("tray item {}{}: {e}", key.bus_name, key.path);
                None
            }
        }
    }

    pub fn key(&self) -> &ItemKey {
        &self.key
    }

    pub fn data(&self) -> ItemData {
        self.data.borrow().clone()
    }

    fn call(&self, method: &str, params: Variant) {
        let m = method.to_owned();
        self.conn.call(
            Some(&self.key.bus_name),
            &self.key.path,
            IFACE,
            method,
            Some(&params),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
            move |r| {
                if let Err(e) = r {
                    tracing::warn!("tray item: {m}: {e}");
                }
            },
        );
    }

    /// The primary action (a left click). Coordinates are advisory on Wayland.
    pub fn activate(&self, x: i32, y: i32) {
        self.call("Activate", (x, y).to_variant());
    }

    /// A middle click.
    pub fn secondary_activate(&self, x: i32, y: i32) {
        self.call("SecondaryActivate", (x, y).to_variant());
    }

    /// Ask the app to show its own context menu (for items without a dbusmenu).
    pub fn context_menu(&self, x: i32, y: i32) {
        self.call("ContextMenu", (x, y).to_variant());
    }

    pub fn scroll(&self, delta: i32, horizontal: bool) {
        let orientation = if horizontal { "horizontal" } else { "vertical" };
        self.call("Scroll", (delta, orientation).to_variant());
    }

    /// The item's menu, if it has a dbusmenu.
    pub async fn menu(&self) -> Option<Vec<MenuNode>> {
        let path = self.data.borrow().menu_path.clone()?;
        Some(menu::fetch(&self.conn, &self.key.bus_name, &path).await)
    }

    /// The user chose entry `id` of the menu.
    pub fn menu_click(&self, id: i32) {
        let menu = self.data.borrow().menu_path.clone();
        if let Some(path) = menu {
            menu::click(&self.conn, &self.key.bus_name, &path, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v<T: ToVariant>(x: T) -> Variant {
        x.to_variant()
    }

    #[test]
    fn plain_item() {
        let mut p = HashMap::new();
        p.insert("Id".to_owned(), v("nm-applet"));
        p.insert("Title".to_owned(), v("Network"));
        p.insert("Status".to_owned(), v("Active"));
        p.insert("IconName".to_owned(), v("network-wired"));
        p.insert(
            "Menu".to_owned(),
            v(glib::variant::ObjectPath::try_from("/menu".to_owned()).unwrap()),
        );
        let d = parse_properties(&p);
        assert_eq!(d.id, "nm-applet");
        assert_eq!(d.status, Status::Active);
        assert_eq!(d.icon.name, "network-wired");
        assert_eq!(d.menu_path.as_deref(), Some("/menu"));
        assert!(!d.item_is_menu);
    }

    #[test]
    fn attention_swaps_the_icon_and_no_menu_is_none() {
        let mut p = HashMap::new();
        p.insert("Status".to_owned(), v("NeedsAttention"));
        p.insert("IconName".to_owned(), v("calm"));
        p.insert("AttentionIconName".to_owned(), v("alarm"));
        p.insert("Menu".to_owned(), v("/NO_DMENU"));
        let d = parse_properties(&p);
        assert_eq!(d.icon.name, "alarm");
        assert_eq!(d.menu_path, None);
    }

    #[test]
    fn the_largest_valid_pixmap_wins() {
        let small = (1i32, 1i32, vec![0u8; 4]);
        let big = (2i32, 2i32, vec![255u8; 16]);
        let short = (4i32, 4i32, vec![0u8; 3]);
        let mut p = HashMap::new();
        p.insert("IconPixmap".to_owned(), v(vec![small, big.clone(), short]));
        let d = parse_properties(&p);
        assert_eq!(
            d.icon.pixmap,
            Some(Pixmap {
                width: 2,
                height: 2,
                argb: big.2
            })
        );
    }
}
