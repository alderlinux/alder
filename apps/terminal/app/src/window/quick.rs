//! The quick terminal (#376, `16f`): the same process and the same model as the window, as a
//! second kind of window. A layer surface hangs from the top edge of the focused screen over
//! every window, with its own tabs, which survive being hidden.
//!
//! F12 is KWin's: Terminal registers it with `kglobalaccel` (`alder_ui::drop_down`) and gets
//! a signal. It is the app action `toggle-quick` that does the work, so a script, a launcher or
//! `gapplication action dev.alderlinux.Terminal toggle-quick` does the same. Nothing is created
//! until the first toggle.
use super::*;
use alder_ui::drop_down;
use alder_view::{Chip, Keycap};
use libadwaita::gio;

/// The action behind F12.
pub(crate) const ACTION: &str = "toggle-quick";

/// What the mockup draws: 1280 by 384 logical pixels (`16f`), never more than most of the
/// screen. There is no token for a surface's size.
const WIDTH: i32 = 1280;
const HEIGHT: i32 = 384;

const SHORTCUT: drop_down::Shortcut = drop_down::Shortcut {
    component: "alder-terminal",
    action: ACTION,
    component_title: "Alder Terminal",
    action_title: "Show or hide the quick terminal",
    key: drop_down::KEY_F12,
};

/// What only the quick window has: the default grove's chip in its footer.
pub(super) struct Parts {
    chip: gtk::Box,
    shown: Option<Chip>,
}

/// The terminal over the footer `16f` draws under it.
pub(super) fn content(overlay: &gtk::Overlay) -> (gtk::Widget, Parts) {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    overlay.set_vexpand(true);
    column.append(overlay);
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    footer.add_css_class("quick-footer");
    let hide = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if let Ok(key) = Keycap::new("F12") {
        hide.append(&alder_ui::widgets::keycap(&key));
    }
    hide.append(&gtk::Label::new(Some("hides it")));
    footer.append(&hide);
    footer.append(&gtk::Label::new(Some(
        "Stays above every window on this screen",
    )));
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    end.set_hexpand(true);
    end.set_halign(gtk::Align::End);
    end.append(&gtk::Label::new(Some("New tabs open in the default grove")));
    let chip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    end.append(&chip);
    footer.append(&end);
    column.append(&footer);
    (column.upcast(), Parts { chip, shown: None })
}

/// The footer's and the frame's style: `16f`'s bottom corners are the panel radius.
pub(crate) fn style(tokens: &Tokens) -> Result<String, String> {
    let space = |name| {
        tokens
            .space(name)
            .ok_or_else(|| format!("no space.{name} token"))
    };
    Ok(format!(
        "
window.terminal-quick-window {{ background: none; box-shadow: none; }}
.alder-app.terminal-quick {{ border-radius: 0 0 {radius}px {radius}px; }}
.quick-footer {{ min-height: 30px; padding: 0 {side}px; color: @alder-ink-3; background: @alder-paper-raised;
  box-shadow: inset 0 1px @alder-hairline; font-size: 11.5px; }}
.quick-footer .alder-chip {{ background: none; padding: 0; color: @alder-ink; font-weight: 600; }}",
        radius = tokens.radius("panel"),
        side = space("4")?,
    ))
}

impl Window {
    /// Show the default grove, as far as Groves has said which it is, in the footer.
    pub(super) fn sync_footer(&mut self) {
        let Some(parts) = &mut self.quick else {
            return;
        };
        let chip = self
            .state
            .menu()
            .iter()
            .find(|row| row.info.is_default)
            .and_then(|row| row.target.chip().ok());
        if chip == parts.shown {
            return;
        }
        while let Some(child) = parts.chip.first_child() {
            parts.chip.remove(&child);
        }
        if let Some(chip) = &chip {
            parts
                .chip
                .append(&crate::header::target_chip(chip, parts.chip.upcast_ref()));
        }
        parts.shown = chip;
    }
}

struct Quick {
    window: adw::ApplicationWindow,
    driver: Rc<RefCell<Window>>,
}

type Slot = Rc<RefCell<Option<Quick>>>;

/// Add the `toggle-quick` action and F12. Called before the application registers, so that
/// the shortcut is registered by the one instance that owns the bus name.
pub(crate) fn install(app: &adw::Application, scheme: alder_ui::AppScheme) {
    let slot: Slot = Rc::default();
    let action = gio::SimpleAction::new(ACTION, None);
    let weak = app.downgrade();
    let toggled = slot.clone();
    action.connect_activate(move |_, _| {
        if let Some(app) = weak.upgrade() {
            toggle(&app, &toggled, scheme);
        }
    });
    app.add_action(&action);
    let weak = app.downgrade();
    app.connect_startup(move |app| {
        // A fixture must not take the key from the real instance.
        if app.flags().contains(gio::ApplicationFlags::NON_UNIQUE) {
            return;
        }
        let Some(connection) = app.dbus_connection() else {
            tracing::warn!("no session bus; F12 is unavailable");
            return;
        };
        let slot = slot.clone();
        let weak = weak.clone();
        drop_down::watch(
            &connection,
            SHORTCUT,
            Rc::new(move || {
                if let Some(app) = weak.upgrade() {
                    toggle(&app, &slot, scheme);
                }
            }),
        );
    });
}

fn toggle(app: &adw::Application, slot: &Slot, scheme: alder_ui::AppScheme) {
    let current = slot
        .borrow()
        .as_ref()
        .map(|quick| (quick.window.clone(), quick.driver.clone()));
    let (window, driver) = match current {
        Some(pair) => pair,
        None => match create(app, scheme) {
            Ok(quick) => {
                let pair = (quick.window.clone(), quick.driver.clone());
                *slot.borrow_mut() = Some(quick);
                pair
            }
            Err(error) => {
                tracing::error!(%error, "cannot open the quick terminal");
                return;
            }
        },
    };
    if window.is_visible() {
        window.set_visible(false);
        return;
    }
    let empty = matches!(
        model::view(&driver.borrow().state),
        Ok(WindowView::Empty(_))
    );
    if empty {
        dispatch(&driver, Event::NewDefaultTab);
    }
    window.present();
}

fn create(app: &adw::Application, scheme: alder_ui::AppScheme) -> Result<Quick, String> {
    crate::ensure_style(scheme);
    let options = crate::prepare(model::State::default(), scheme)?;
    let (window, driver) = build(app, &options, true)?;
    // The frame draws the rounded bottom corners; the window behind it must not paint square ones.
    window.add_css_class("terminal-quick-window");
    drop_down::drop_down_surface(window.upcast_ref(), "alder-terminal-quick");
    let (screen, _) = screen_size();
    window.set_default_size(WIDTH.min(screen.saturating_mul(9) / 10), HEIGHT);
    wire(&window, &driver);
    Ok(Quick { window, driver })
}

/// The first monitor's logical size, or the mockup's when there is none to ask.
pub(super) fn screen_size() -> (i32, i32) {
    gtk::gdk::Display::default()
        .and_then(|display| display.monitors().item(0))
        .and_then(|monitor| monitor.downcast::<gtk::gdk::Monitor>().ok())
        .map(|monitor| {
            let area = monitor.geometry();
            (area.width(), area.height())
        })
        .unwrap_or((WIDTH, HEIGHT))
}

/// What the two toggles do.
fn wire(window: &adw::ApplicationWindow, driver: &Rc<RefCell<Window>>) {
    let (pin, expand) = {
        let ui = driver.borrow();
        (ui.header.pin.clone(), ui.header.expand.clone())
    };
    if let Some(expand) = expand {
        let weak = window.downgrade();
        expand.connect_toggled(move |button| {
            if let Some(window) = weak.upgrade() {
                drop_down::set_expanded(window.upcast_ref(), button.is_active());
                // The surface was sized for the top edge; ask for a fresh size.
                if button.is_active() {
                    window.set_default_size(0, 0);
                } else {
                    window.set_default_size(
                        WIDTH.min(screen_size().0.saturating_mul(9) / 10),
                        HEIGHT,
                    );
                }
            }
        });
    }
    // "Keep it open": pinned, the keyboard is the surface's only while it is clicked, so the
    // person can work in another window with it still up. Unpinned, it holds the keyboard until
    // F12 hides it, so what is typed arrives at once.
    if let Some(pin) = pin {
        let weak = window.downgrade();
        pin.connect_toggled(move |button| {
            if let Some(window) = weak.upgrade() {
                drop_down::set_keyboard_exclusive(window.upcast_ref(), !button.is_active());
            }
        });
    }
}
