use gtk4 as gtk;
use gtk4::prelude::*;

/// What the three window buttons ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAction {
    /// The first button.
    Minimize,
    /// The second.
    Maximize,
    /// The third.
    Close,
}

/// The frame every app window shares: an optional sidebar on the left, then the header over the
/// content. Build the parts with [`sidebar`](super::sidebar), [`header`](super::header) and the
/// app's own content. The frame draws the window's rounded corners and clips to them.
pub fn app_window(
    sidebar: Option<&gtk::Widget>,
    header: &gtk::Widget,
    content: &gtk::Widget,
) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("alder-app");
    root.set_overflow(gtk::Overflow::Hidden);
    if let Some(side) = sidebar {
        root.append(side);
    }
    let main = gtk::Box::new(gtk::Orientation::Vertical, 0);
    main.add_css_class("alder-main");
    main.set_hexpand(true);
    main.append(header);
    content.set_vexpand(true);
    main.append(content);
    root.append(&main);
    root.upcast()
}
