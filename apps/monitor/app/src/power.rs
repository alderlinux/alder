//! Power (14j): measured draw chart in watts, sourced battery and power-mode
//! figures (no schedule), clearly labelled attributed estimates (MN10), and
//! explicit-click power mode switching restricted to offered modes (MN6).
use std::{cell::RefCell, rc::Rc};

use alder_monitor_model::{
    OverviewView,
    power::{
        PowerChart, PowerCommand, PowerEvent, PowerFigures, PowerMode, PowerPage,
        PowerProfileState, PowerSuggestion, suggest_mode,
    },
};
use alder_shell_model::quick::Profile;
use alder_system::System;
use alder_ui::widgets;
use alder_view::{Action, ActionId, Banner, IconName, Label, SeriesSlot, Text, Tone, ViewError};
use libadwaita::{glib::markup_escape_text, gtk, prelude::*};

use crate::overview::{column, heading, icon, label, line, marker};

pub fn to_profile(mode: PowerMode) -> Profile {
    match mode {
        PowerMode::PowerSaver => Profile::PowerSaver,
        PowerMode::Balanced => Profile::Balanced,
        PowerMode::Performance => Profile::Performance,
    }
}

pub fn from_profile(profile: Profile) -> PowerMode {
    match profile {
        Profile::PowerSaver => PowerMode::PowerSaver,
        Profile::Balanced => PowerMode::Balanced,
        Profile::Performance => PowerMode::Performance,
    }
}

pub struct Page {
    pub root: gtk::ScrolledWindow,
    body: gtk::Box,
    fixture: bool,
    profile_state: Rc<RefCell<PowerProfileState>>,
    view: RefCell<Option<OverviewView>>,
}

impl Page {
    pub fn new(view: &OverviewView, fixture: bool) -> Result<Rc<Self>, ViewError> {
        let body = column("overview");
        let root = gtk::ScrolledWindow::builder().child(&body).build();
        let initial_profile = view
            .power_page
            .as_ref()
            .ok()
            .and_then(|p| p.as_ref())
            .map(|p| {
                let mut state = PowerProfileState::default();
                let cmd = state.step(PowerEvent::Observed {
                    active: p.active_mode,
                    offered: p.offered_modes.clone(),
                });
                debug_assert_eq!(cmd, PowerCommand::None);
                state
            })
            .unwrap_or_default();
        let this = Rc::new(Self {
            root,
            body,
            fixture,
            profile_state: Rc::new(RefCell::new(initial_profile)),
            view: RefCell::new(Some(view.clone())),
        });
        this.draw()?;
        Ok(this)
    }

    pub fn update(self: &Rc<Self>, view: &OverviewView) -> Result<(), ViewError> {
        self.view.replace(Some(view.clone()));
        let observed = view
            .power_page
            .as_ref()
            .ok()
            .and_then(|p| p.as_ref())
            .map(|p| {
                let on_battery = p
                    .figures
                    .battery
                    .is_some_and(|b| b.state == alder_monitor_model::BatteryState::OnBattery);
                let draw = view
                    .laptop
                    .battery
                    .as_ref()
                    .and_then(|b| b.draw)
                    .map(|d| d.power);
                let heavy = matches!(
                    view.headline,
                    alder_monitor_model::Headline::Building { .. }
                        | alder_monitor_model::Headline::AtLimit { .. }
                );
                (
                    p.active_mode,
                    p.offered_modes.clone(),
                    on_battery,
                    draw,
                    heavy,
                )
            });
        if let Some((active, offered, on_battery, draw, heavy_load)) = observed {
            let mut state = self.profile_state.borrow_mut();
            if !self.fixture {
                let cmd = state.step(PowerEvent::Observed { active, offered });
                debug_assert_eq!(cmd, PowerCommand::None);
            }
            let cmd = state.step(PowerEvent::SampleUpdated {
                on_battery,
                draw,
                heavy_load,
            });
            debug_assert_eq!(cmd, PowerCommand::None);
        }
        self.draw()
    }

    fn select_mode(self: &Rc<Self>, mode: PowerMode) {
        let cmd = self
            .profile_state
            .borrow_mut()
            .step(PowerEvent::UserSelectedMode(mode));
        if let PowerCommand::SetPowerProfile(target) = cmd {
            if self.fixture {
                self.profile_state
                    .borrow_mut()
                    .step(PowerEvent::ProfileApplied(target));
            } else {
                let target_profile = to_profile(target);
                let outcome = match System::connect() {
                    Some(sys) => {
                        let offered = sys.profiles_offered();
                        if offered.contains(&target_profile) {
                            sys.set_profile(target_profile);
                            PowerEvent::ProfileApplied(target)
                        } else {
                            PowerEvent::ProfileRefused {
                                mode: target,
                                reason: Text::new("Mode is not offered by this computer."),
                            }
                        }
                    }
                    None => PowerEvent::ProfileRefused {
                        mode: target,
                        reason: Text::new("Power service is unavailable."),
                    },
                };
                self.profile_state.borrow_mut().step(outcome);
            }
        }
        if let Err(error) = self.draw() {
            tracing::warn!(%error, "cannot display Power");
        }
    }

    fn dismiss_error(self: &Rc<Self>) {
        self.profile_state
            .borrow_mut()
            .step(PowerEvent::DismissError);
        if let Err(error) = self.draw() {
            tracing::warn!(%error, "cannot display Power");
        }
    }

    fn draw(self: &Rc<Self>) -> Result<(), ViewError> {
        let view = self.view.borrow().clone();
        let Some(view) = view else {
            return Ok(());
        };
        let page = view.power_page.as_ref().map_err(Clone::clone)?;
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        let Some(page) = page else {
            return Ok(());
        };
        let profile = self.profile_state.borrow().clone();
        let header = heading(
            &view,
            "battery-medium",
            "Power",
            &markup_escape_text(page.headline.as_str()),
        )?;
        self.body.append(&header);
        if let Some(err) = &profile.error {
            let banner = Banner {
                tone: Tone::Warn,
                icon: Some(IconName::new("circle-alert")?),
                title: Text::new("Power mode unchanged"),
                detail: Some(err.clone()),
                actions: vec![Action::new(
                    ActionId::new("dismiss-power-error")?,
                    Text::new("Dismiss"),
                    Label::new("Dismiss power mode error")?,
                )],
            };
            let wrap = column("apps-banner");
            let weak = Rc::downgrade(self);
            wrap.append(&widgets::banner(&banner, move |_| {
                if let Some(this) = weak.upgrade() {
                    this.dismiss_error();
                }
            }));
            self.body.append(&wrap);
        }
        if let Some(plot) = &page.chart {
            self.body.append(&chart(plot));
        }
        let active_mode = profile.active.or(page.figures.power_mode);
        let mut figures = page.figures.clone();
        figures.power_mode = active_mode;
        if figures.any() {
            self.body.append(&stats(&figures));
        }
        if !page.estimates.is_empty() {
            self.body.append(&estimates(page));
        }
        let on_battery = page
            .figures
            .battery
            .is_some_and(|b| b.state == alder_monitor_model::BatteryState::OnBattery);
        let building = matches!(
            view.headline,
            alder_monitor_model::Headline::Building { .. }
        );
        let suggestion =
            suggest_mode(active_mode, &profile.offered, on_battery, building).or_else(|| {
                page.suggestion.clone().filter(|s| {
                    profile.offered.contains(&s.target) && Some(s.target) != active_mode
                })
            });
        if let Some(suggestion) = suggestion {
            self.body
                .append(&self.suggestion_band(&suggestion, profile.pending.is_some())?);
        }
        Ok(())
    }

    fn suggestion_band(
        self: &Rc<Self>,
        suggestion: &PowerSuggestion,
        busy: bool,
    ) -> Result<gtk::Box, ViewError> {
        let band = line("info-band");
        let glyph = icon("leaf")?;
        glyph.set_valign(gtk::Align::Center);
        band.append(&glyph);
        let caption = label(suggestion.explanation.as_str(), "secondary");
        caption.set_wrap(true);
        caption.set_hexpand(true);
        band.append(&caption);
        let button = gtk::Button::with_label(suggestion.button_label.as_str());
        button.add_css_class("power-mode-btn");
        button.set_valign(gtk::Align::Center);
        button.set_sensitive(!busy);
        button.update_property(&[gtk::accessible::Property::Label(&format!(
            "Switch power mode to {}",
            suggestion.button_label.as_str()
        ))]);
        let target = suggestion.target;
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.select_mode(target);
            }
        });
        band.append(&button);
        Ok(band)
    }
}

fn chart(view: &PowerChart) -> gtk::Box {
    let card = column("transfer-chart");
    card.add_css_class("panel");
    let legend = line("transfer-legend");
    let key = line("key");
    key.append(&marker(SeriesSlot::Storage));
    key.append(&label("Drawing", "secondary"));
    key.append(&label(&view.drawing.to_string(), "strong"));
    legend.append(&key);
    let caption = label("Last minute", "faint");
    caption.set_xalign(1.0);
    caption.set_hexpand(true);
    legend.append(&caption);
    card.append(&legend);
    let plot = gtk::Overlay::new();
    plot.add_css_class("plot");
    plot.set_child(Some(&widgets::area(&view.chart)));
    for (text, align) in [
        (view.top.to_string(), gtk::Align::Start),
        (view.middle.to_string(), gtk::Align::Center),
    ] {
        let tick = label(&text, "faint");
        tick.set_valign(align);
        tick.set_halign(gtk::Align::Start);
        plot.add_overlay(&tick);
    }
    card.append(&plot);
    let when = line("when");
    let since = label(view.since.as_str(), "faint");
    since.set_hexpand(true);
    when.append(&since);
    when.append(&label("now", "faint"));
    card.append(&when);
    card
}

fn stats(figures: &PowerFigures) -> gtk::Box {
    let row = line("stats");
    row.add_css_class("panel");
    row.set_homogeneous(true);
    let add = |name: &str, value: String, sub: Option<String>| {
        let stat = column("stat");
        stat.append(&label(name, "eyebrow"));
        let figure = line("stat-value");
        figure.append(&label(&value, "strong"));
        if let Some(sub) = sub {
            let detail = label(&sub, "secondary");
            detail.set_valign(gtk::Align::End);
            figure.append(&detail);
        }
        stat.append(&figure);
        row.append(&stat);
    };
    if let Some(bat) = figures.battery {
        add(
            "BATTERY",
            bat.level.to_string(),
            bat.state_label().map(str::to_owned),
        );
    }
    if let Some(left) = &figures.time_left {
        add(
            "TIME LEFT",
            left.duration.to_string(),
            Some(left.detail.as_str().to_owned()),
        );
    }
    if let Some(health) = figures.health {
        add(
            "HEALTH",
            health.to_string(),
            Some("of its design".to_owned()),
        );
    }
    if let Some(limit) = figures.charge_limit {
        // Charge limit only, never an invented schedule (RFC Q13).
        add("CHARGE LIMIT", limit.to_string(), None);
    }
    if let Some(mode) = figures.power_mode {
        add("POWER MODE", mode.label().to_owned(), None);
    }
    row
}

fn estimates(page: &PowerPage) -> gtk::Box {
    let section = column("power-estimates");
    let head = line("network-head");
    let title = label("USING THE MOST POWER", "eyebrow");
    title.set_hexpand(true);
    head.append(&title);
    if let Some(caption) = &page.estimates_caption {
        let note = label(caption.as_str(), "secondary");
        note.set_xalign(1.0);
        head.append(&note);
    }
    section.append(&head);
    let list = column("panel");
    list.add_css_class("storage-list");
    for est in &page.estimates {
        let usage = widgets::usage_row(&est.row, false);
        if let Some(name) = &est.desktop_icon {
            let row = line("desktop-app");
            row.append(&gtk::Image::from_icon_name(name.as_str()));
            usage.set_hexpand(true);
            row.append(&usage);
            list.append(&row);
        } else {
            list.append(&usage);
        }
    }
    section.append(&list);
    section
}
