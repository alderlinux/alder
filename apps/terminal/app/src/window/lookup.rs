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
    fn begin(&self) -> Option<Rc<groves::Lookup>> {
        let app = self.window.upgrade()?.application()?;
        self.groves.begin(app.dbus_connection()?)
    }

    fn targets(&mut self, rows: Vec<GroveInfo>) {
        self.state = model::step(std::mem::take(&mut self.state), Event::TargetsChanged(rows)).0;
    }

    pub(super) fn load_menu(&mut self, driver: Weak<RefCell<Self>>, fill: crate::menu::Fill) {
        #[cfg(feature = "fixture")]
        if self.fixture {
            fill(self.state.menu().to_vec());
            return;
        }
        if self.state.focused().is_some() {
            self.opening = None;
        }
        self.targets(vec![]);
        self.popup = self.begin();
        let lookup = self.popup.clone();
        let now = Instant::now();
        let end = now.checked_add(groves::INITIAL).unwrap_or(now);
        self.menu_task = Some(groves::Task::new(async move {
            let rows = groves::rows(lookup.as_deref(), None, end).await;
            if let Some(driver) = driver.upgrade() {
                let mut ui = driver.borrow_mut();
                if ui.header.menu.popover.is_visible() {
                    ui.targets(rows);
                    fill(ui.state.menu().to_vec());
                }
            }
        }));
    }

    pub(super) fn numbered(&mut self, driver: Weak<RefCell<Self>>, key: MenuKey) -> Option<Event> {
        #[cfg(feature = "fixture")]
        if self.fixture {
            return self.state.menu_choice(key);
        }
        if self.header.menu.popover.is_visible() {
            return self.state.menu_choice(key);
        }
        // An unassigned shortcut must not cancel the first tab of the window.
        if self.state.focused().is_some() {
            self.read(driver, Read::Numbered(key));
        }
        None
    }

    pub(super) fn read(&mut self, driver: Weak<RefCell<Self>>, read: Read) {
        // Local saturation isn't evidence that the default is the host.
        if matches!(read, Read::Default) && self.groves.full() {
            return;
        }
        self.opening = None;
        let lookup = if matches!(read, Read::Named(..)) && self.header.menu.popover.is_visible() {
            self.popup.take()
        } else {
            self.begin()
        };
        let now = Instant::now();
        let end = now.checked_add(groves::WAIT).unwrap_or(now);
        let initial = now.checked_add(groves::INITIAL).unwrap_or(now);
        self.opening = Some(groves::Task::new(async move {
            let Some(event) = read.answer(lookup.as_deref(), initial).await else {
                return;
            };
            if let Some(driver) = driver.upgrade() {
                deliver(&driver, event, lookup.map(|lookup| (lookup, end)));
            }
        }));
    }
}
