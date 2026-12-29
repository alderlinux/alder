//! Startup apps (14k): desktop startup entries, measured first-minute impact,
//! and switches affecting the next sign-in only. Groves startup stays deferred
//! per Monitor RFC Q7.
use std::{cell::RefCell, rc::Rc};

use alder_apps::{Apps, Subscription};
use alder_apps_gio::{Dirs, GioApps};
use alder_monitor_model::startup::{
    StartupCommand, StartupEvent, StartupRow, StartupState, run_command,
};
use alder_ui::widgets;
use alder_view::{Lead, ViewError};
use libadwaita::{glib, gtk, prelude::*};

use crate::overview::{column, icon, label, line};

pub struct Page {
    pub root: gtk::ScrolledWindow,
    body: gtk::Box,
    state: Rc<RefCell<StartupState>>,
    port: Rc<dyn Apps>,
    _subscription: RefCell<Option<Subscription>>,
    on_count: Rc<dyn Fn(Option<u32>)>,
}

impl Page {
    pub fn new(
        initial: Option<StartupState>,
        fixture: bool,
        on_count: impl Fn(Option<u32>) + 'static,
    ) -> Result<Rc<Self>, ViewError> {
        let body = column("overview");
        let root = gtk::ScrolledWindow::builder().child(&body).build();
        let (state, port): (StartupState, Rc<dyn Apps>) = if fixture {
            let seeded = initial
                .or_else(alder_monitor_model::fixtures::startup_apps_state)
                .unwrap_or_default();
            (
                seeded,
                Rc::new(alder_monitor_model::fixtures::startup_apps_fake()),
            )
        } else {
            let gio_apps: Rc<dyn Apps> = Rc::new(GioApps::new(Dirs::from_environment()));
            let mut s = StartupState::default();
            let ev = run_command(gio_apps.as_ref(), StartupCommand::Reload);
            s.step(ev);
            (s, gio_apps)
        };
        let page = Rc::new(Self {
            root,
            body,
            state: Rc::new(RefCell::new(state)),
            port,
            _subscription: RefCell::new(None),
            on_count: Rc::new(on_count),
        });
        let weak = Rc::downgrade(&page);
        let sub = page.port.watch(Box::new(move |change| {
            let change = change.clone();
            let weak = weak.clone();
            // Defer out of the watcher callback so we never re-enter `Apps`.
            glib::idle_add_local_once(move || {
                if let Some(page) = weak.upgrade() {
                    page.dispatch(StartupEvent::ExternalChanged(change));
                }
            });
        }));
        page._subscription.replace(Some(sub));
        page.draw()?;
        Ok(page)
    }

    fn dispatch(self: &Rc<Self>, event: StartupEvent) {
        let commands = self.state.borrow_mut().step(event);
        for command in commands {
            let result_event = run_command(self.port.as_ref(), command);
            let follow_up = self.state.borrow_mut().step(result_event);
            debug_assert!(follow_up.is_empty());
        }
        let count = self.state.borrow().enabled_count();
        (self.on_count)(count);
        if let Err(error) = self.draw() {
            tracing::warn!(%error, "cannot display Startup apps");
        }
    }

    fn draw(self: &Rc<Self>) -> Result<(), ViewError> {
        let view = self.state.borrow().view()?;
        let hero = startup_hero(view.headline.as_str())?;
        let note = info_band(view.note.as_str())?;
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        self.body.append(&hero);
        if let Some(banner) = &view.error {
            let box_wrap = column("apps-banner");
            box_wrap.append(&widgets::banner(banner, |_| {}));
            self.body.append(&box_wrap);
        }
        if let Some(unavailable) = &view.unavailable {
            let panel = column("panel");
            panel.add_css_class("startup-empty");
            panel.append(&widgets::empty_state(unavailable, |_| {}));
            self.body.append(&panel);
        } else {
            let head = line("startup-head");
            let title = label("APPS", "eyebrow");
            title.set_hexpand(true);
            head.append(&title);
            let imp = label("IMPACT", "eyebrow");
            imp.set_xalign(1.0);
            imp.add_css_class("startup-impact-head");
            head.append(&imp);
            let spacer = line("startup-switch-slot");
            head.append(&spacer);
            self.body.append(&head);

            let list = column("panel");
            list.add_css_class("startup-list");
            if view.rows.is_empty() {
                let empty = label("No desktop startup apps configured.", "secondary");
                empty.add_css_class("startup-none");
                list.append(&empty);
            } else {
                for row in &view.rows {
                    list.append(&self.row(row));
                }
            }
            self.body.append(&list);
        }
        self.body.append(&note);
        Ok(())
    }

    fn row(self: &Rc<Self>, item: &StartupRow) -> gtk::Box {
        let row = line("startup-row");
        match &item.lead {
            Lead::App(name) => {
                let img = widgets::app_icon(name);
                img.add_css_class("startup-lead");
                row.append(&img);
            }
            Lead::Icon(name) => {
                let badge = line("startup-glyph");
                badge.set_halign(gtk::Align::Center);
                badge.set_valign(gtk::Align::Center);
                badge.append(&widgets::icon(name));
                row.append(&badge);
            }
            Lead::Grove(m, d) => {
                row.append(&widgets::monogram(*m, *d, widgets::MonogramSize::Small));
            }
            Lead::None => {
                if let Some(name) = &item.desktop_icon {
                    let img = gtk::Image::from_icon_name(name.as_str());
                    img.add_css_class("startup-lead");
                    row.append(&img);
                } else {
                    let badge = line("startup-glyph");
                    badge.set_halign(gtk::Align::Center);
                    badge.set_valign(gtk::Align::Center);
                    if let Ok(ic) = icon("rocket") {
                        badge.append(&ic);
                    }
                    row.append(&badge);
                }
            }
        }
        let text = column("startup-text");
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        text.append(&label(item.name.as_str(), "strong"));
        let desc = label(item.description.as_str(), "secondary");
        desc.set_wrap(true);
        text.append(&desc);
        row.append(&text);

        let impact = label(item.impact.map_or("", |i| i.as_str()), "startup-impact");
        impact.set_xalign(1.0);
        impact.set_valign(gtk::Align::Center);
        if item.impact.is_some_and(|i| i.is_warning()) {
            impact.add_css_class("hi");
        }
        row.append(&impact);

        let slot = line("startup-switch-slot");
        slot.set_valign(gtk::Align::Center);
        slot.set_halign(gtk::Align::End);
        let switch = gtk::Switch::new();
        switch.set_active(item.enabled);
        switch.set_state(item.enabled);
        switch.set_sensitive(!item.busy);
        switch.update_property(&[gtk::accessible::Property::Label(&format!(
            "{}: start at sign-in",
            item.name.as_str()
        ))]);
        let app_id = item.id.clone();
        let weak = Rc::downgrade(self);
        switch.connect_state_set(move |_, desired| {
            if let Some(page) = weak.upgrade() {
                page.dispatch(StartupEvent::Toggle {
                    app: app_id.clone(),
                    on: desired,
                });
            }
            // The model redraws the switch from confirmed state (or rolls back on refusal).
            glib::Propagation::Stop
        });
        slot.append(&switch);
        row.append(&slot);
        row
    }
}

fn startup_hero(body: &str) -> Result<gtk::Box, ViewError> {
    let hero = line("hero");
    let mark = icon("rocket")?;
    mark.set_valign(gtk::Align::Start);
    mark.add_css_class("mark");
    hero.append(&mark);
    let words = column("words");
    words.set_hexpand(true);
    let title = label("Startup apps", "headline");
    title.set_wrap(true);
    words.append(&title);
    let caption = label(body, "explanation");
    caption.set_wrap(true);
    caption.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    words.append(&caption);
    hero.append(&words);
    Ok(hero)
}

fn info_band(text: &str) -> Result<gtk::Box, ViewError> {
    let band = line("info-band");
    let glyph = icon("info")?;
    glyph.set_valign(gtk::Align::Center);
    band.append(&glyph);
    let caption = label(text, "secondary");
    caption.set_wrap(true);
    caption.set_hexpand(true);
    band.append(&caption);
    Ok(band)
}
