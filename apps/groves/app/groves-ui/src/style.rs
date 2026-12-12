//! Loads the generated stylesheet for the current light or dark style.

use relm4::adw;
use relm4::gtk;

const LIGHT: &str = include_str!("../resources/gtk-light.css");
const DARK: &str = include_str!("../resources/gtk-dark.css");

/// Install the stylesheet and keep it in step with the system's style.
pub fn install() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let manager = adw::StyleManager::default();
    let apply = move |m: &adw::StyleManager| {
        provider.load_from_string(if m.is_dark() { DARK } else { LIGHT });
    };
    apply(&manager);
    manager.connect_dark_notify(apply);
}
