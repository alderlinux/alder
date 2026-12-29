//! GTK owns the lifetimes. A newer unresolved choice replaces the previous one;
//! once a pane exists it owns its wait independently, even in the background.
use super::{Window, deliver, groves};
use alder_terminal_model::{self as model, Event, MenuKey};
use groves::Read;
use groves_core::port::GroveInfo;
use libadwaita::prelude::*;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
    time::Instant,
};

impl Window {
    pub(super) fn begin(&self) -> Option<Rc<groves::Lookup>> {
        let app = self.window.upgrade()?.application()?;
        self.groves.begin(app.dbus_connection()?)
    }

    fn targets(&mut self, rows: Vec<GroveInfo>) {
        self.state = model::step(std::mem::take(&mut self.state), Event::TargetsChanged(rows)).0;
    }

    pub(super) fn load_menu(&mut self, driver: Weak<RefCell<Self>>, fill: crate::menu::Fill) {
        #[cfg(feature = "fixture")]
        if self.fixture {
            fill(self.state.menu().to_vec(), self.settings.when_stopped);
            return;
        }
        if self.state.focused().is_some() {
            self.finish_opening();
        }
        self.popup = self.begin();
        let lookup = self.popup.clone();
        let now = Instant::now();
        let end = now.checked_add(groves::INITIAL).unwrap_or(now);
        self.menu_task = Some(groves::Task::new(async move {
            let rows = groves::rows(lookup.as_deref(), None, end).await;
            if let Some(driver) = driver.upgrade() {
                let mut ui = driver.borrow_mut();
                ui.menu_task = None;
                if ui.header.menu.popover.is_visible() {
                    ui.targets(rows);
                    fill(ui.state.menu().to_vec(), ui.settings.when_stopped);
                }
            }
        }));
    }

    // Key propagation is synchronous. Bind digits to the last complete default
    // or menu snapshot; additions and reordering wait for the next refresh.
    // Never apply an old mapping to a popup that hasn't received its rows yet.
    pub(super) fn numbered(&self, key: MenuKey) -> Option<Event> {
        if self.header.menu.popover.is_visible() && self.menu_task.is_some() {
            return None;
        }
        self.state.menu_choice(key)
    }

    pub(super) fn start_opening(&mut self, place: model::Placement, task: groves::Task) {
        self.opening = Some((place, task));
        self.search = None;
        // A popover can restore focus before its closed handler runs. Exclude
        // every grid from focus traversal until the model has a destination.
        self.stack.set_can_focus(false);
        self.overlay.set_focusable(true);
        if !self.header.menu.popover.is_visible() {
            self.overlay.grab_focus();
        }
    }

    pub(super) fn finish_opening(&mut self) -> bool {
        if self.opening.take().is_none() {
            return false;
        }
        self.overlay.set_focusable(false);
        self.stack.set_can_focus(true);
        true
    }

    pub(super) fn read(&mut self, driver: Weak<RefCell<Self>>, read: Read) {
        // Local saturation isn't evidence that the default is the host.
        if matches!(read, Read::Default) && self.groves.full() {
            return;
        }
        self.finish_opening();
        let lookup = if matches!(read, Read::Named(..)) && self.header.menu.popover.is_visible() {
            self.popup.take()
        } else {
            self.begin()
        };
        let now = Instant::now();
        let end = now.checked_add(groves::WAIT).unwrap_or(now);
        let initial = now.checked_add(groves::INITIAL).unwrap_or(now);
        let place = match &read {
            Read::Default => model::Placement::Tab,
            Read::Named(_, place) => *place,
        };
        self.start_opening(
            place,
            groves::Task::new(async move {
                let (event, snapshot) = read.answer(lookup.as_deref(), initial).await;
                if let Some(driver) = driver.upgrade() {
                    if let Some(rows) = snapshot {
                        let mut ui = driver.borrow_mut();
                        if !ui.header.menu.popover.is_visible() || ui.menu_task.is_some() {
                            ui.targets(rows);
                        }
                    }
                    deliver(&driver, event, lookup.map(|lookup| (lookup, end)));
                }
            }),
        );
    }
}

#[cfg(all(test, feature = "fixture"))]
mod tests {
    use super::super::*;
    use gtk::gdk::{Key, ModifierType as M};
    use libadwaita::gio;

    // Run alone with a private display and bus. The fixture only replays grids;
    // the delayed responses below never request a worker or start a child.
    #[test]
    fn unresolved_choices_keep_input_off_the_host() {
        if std::env::var("ALDER_TEST_TERMINAL_FOCUS").as_deref() != Ok("1") {
            return;
        }
        adw::init().unwrap();
        let app = adw::Application::builder()
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(gio::Cancellable::NONE).unwrap();
        let options = crate::parse(&["--fixture".into(), "host-only".into()]).unwrap();
        let (window, driver) = build(&app, &options, false).unwrap();
        driver.borrow_mut().show_fixture(&options).unwrap();
        window.present();
        let drain = || {
            let context = glib::MainContext::default();
            while context.iteration(false) {}
        };
        drain();
        let focus = || RootExt::focus(&window).unwrap();
        let host = driver.borrow().focus_target().unwrap();
        let sink = driver.borrow().overlay.clone().upcast::<gtk::Widget>();
        assert_eq!(focus(), host);

        let button = driver.borrow().header.menu.button.clone();
        button.popup();
        drain();
        driver.borrow_mut().start_opening(
            model::Placement::Tab,
            groves::Task::new(std::future::pending()),
        );
        button.popdown();
        drain();
        assert_eq!(focus(), sink);
        assert!(!host.grab_focus());
        let name = groves_core::kernel::GroveName::parse("gone").unwrap();
        dispatch(
            &driver,
            Event::GroveRead(name, model::Placement::Tab, vec![]),
        );
        assert_eq!(focus(), host);

        let queue_default = || {
            let weak = Rc::downgrade(&driver);
            driver.borrow_mut().start_opening(
                model::Placement::Tab,
                groves::Task::new(async move {
                    dispatch(&weak.upgrade().unwrap(), Event::DefaultRead(Ok(None)));
                }),
            );
            assert_eq!(focus(), sink);
        };
        queue_default();
        let keys = window
            .observe_controllers()
            .iter::<glib::Object>()
            .find_map(|c| c.unwrap().downcast::<gtk::EventControllerKey>().ok())
            .unwrap();
        let mods = M::CONTROL_MASK | M::ALT_MASK;
        assert!(!keys.emit_by_name::<bool>("key-pressed", &[&Key::_9, &0u32, &mods]));
        drain();
        assert_ne!(focus(), host);
        assert_ne!(focus(), sink);
        assert_eq!(focus(), driver.borrow().focus_target().unwrap());

        queue_default();
        let mods = M::CONTROL_MASK | M::SHIFT_MASK;
        assert!(keys.emit_by_name::<bool>("key-pressed", &[&Key::D, &0u32, &mods]));
        let split = driver.borrow().state.focused();
        drain();
        assert!(driver.borrow().state.is_split());
        assert_eq!(driver.borrow().state.focused(), split);
        assert_eq!(focus(), driver.borrow().focus_target().unwrap());
        assert_ne!(focus(), sink);

        // Queue another tab, but let the last child exit before the answer
        // is dispatched. No stale grid or tab should survive the gap.
        dispatch(&driver, Event::CloseCurrent);
        drain();
        let last = driver.borrow().state.focused().unwrap();
        queue_default();
        dispatch(&driver, Event::SessionExited(last));
        assert!(window.is_visible());
        assert!(driver.borrow().sessions.is_empty());
        assert!(driver.borrow().pages.is_empty());
        drain();
        let opened = driver.borrow().state.focused().unwrap();
        assert_ne!(opened, last);
        assert_eq!(focus(), driver.borrow().focus_target().unwrap());
        queue_default();
        dispatch(&driver, Event::CloseCurrent);
        drain();
        assert!(!window.is_visible());
        assert!(driver.borrow().opening.is_none());
    }
}
