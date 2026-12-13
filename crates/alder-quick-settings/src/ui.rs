//! The panel's widgets. Readings in, widgets out; every click calls `alder-system` and re-reads.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use alder_apps::open::{Launch, Launcher};
use alder_domain::AppId;
use alder_shell_model::desk::{QuickTile, Shift, hidden_from, not_shown, shifted, shown_with};
use alder_shell_model::quick::{
    Battery, Bluetooth, NightLight, Player, Profile, Tile, Volume, Wifi, bluetooth_tile,
    dark_style_tile, dnd_tile, media_card, night_light_tile, profile_tile, wifi_tile,
};
use alder_system::System;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

/// What the panel shows; filled from the machine or from the fixture.
#[derive(Clone)]
struct Readings {
    wifi: Wifi,
    bluetooth: Bluetooth,
    profile: Option<Profile>,
    volume: Volume,
    battery: Option<Battery>,
}

impl Readings {
    #[cfg(feature = "fixture")]
    fn fixture() -> Readings {
        Readings {
            wifi: Wifi::On {
                network: Some("Fenwick 5G".into()),
            },
            bluetooth: Bluetooth::On {
                device: Some("WH-1000XM5".into()),
            },
            profile: Some(Profile::Balanced),
            volume: Volume {
                percent: 72,
                muted: false,
            },
            battery: Some(Battery {
                percent: 82,
                charging: false,
                seconds: 5 * 3600 + 20 * 60,
            }),
        }
    }

    fn read(sys: &Option<System>) -> Readings {
        let Some(s) = sys else {
            return Readings {
                wifi: Wifi::Absent,
                bluetooth: Bluetooth::Absent,
                profile: None,
                volume: alder_system::volume().unwrap_or(Volume {
                    percent: 0,
                    muted: true,
                }),
                battery: None,
            };
        };
        Readings {
            wifi: s.wifi(),
            bluetooth: s.bluetooth(),
            profile: s.profile(),
            volume: alder_system::volume().unwrap_or(Volume {
                percent: 0,
                muted: true,
            }),
            battery: s.battery(),
        }
    }
}

/// A tile as drawn: which, how it looks, what a press does, and the Settings page behind it.
type Offer = (QuickTile, Tile, Box<dyn Fn(&Rc<Panel>)>, &'static str);

pub struct Panel {
    window: gtk::Window,
    body: gtk::Box,
    mode: gio::SimpleAction,
    sys: Option<System>,
    fixture: bool,
    open: Cell<bool>,
    /// A slider drag in progress: do not rebuild the widgets under the user's finger.
    dragging: Cell<bool>,
    last: RefCell<Option<Readings>>,
    /// The tiles shown and their order, from `desk.toml` (`[quick_settings] tiles`).
    tiles: RefCell<Vec<QuickTile>>,
    following: RefCell<Option<alder_config_gio::Followed>>,
    /// Whether the desk is dark, as the appearance service says; `None` when it is not running.
    dark: Cell<Option<bool>>,
    /// Whether the tile list is being edited.
    editing: Cell<bool>,
    /// The user's session services: Do not disturb and Night light.
    session: Option<crate::session::Session>,
}

/// The app a control opens: the Settings app for the gear, a settings page for a tile's arrow.
fn settings_target(page: &str) -> &str {
    if page.is_empty() {
        "systemsettings"
    } else {
        page
    }
}

/// Ask `launcher` for the page. Every attempt is logged, and so is every failure: a control that
/// does nothing must say why (#713).
fn open_with(launcher: &dyn Launcher, page: &str) {
    let id = settings_target(page);
    tracing::info!("opening {id}");
    if let Err(e) = launcher.launch(&Launch::Activate(AppId::new(id))) {
        tracing::warn!("opening {id} failed: {e}");
    }
}

fn open_settings(page: &str) {
    open_with(
        &alder_apps_gio::GioLauncher::new(alder_ui::activation_token),
        page,
    );
}

impl Panel {
    pub fn new(app: &gtk::Application) -> Rc<Panel> {
        let tokens = alder_tokens::Tokens::load().ok();
        let width = tokens.as_ref().map_or(392.0, |t| t.shell("panel-width")) as i32;
        let gap = tokens.as_ref().map_or(8.0, |t| t.shell("panel-gap")) as i32;
        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.add_css_class("alder-surface");
        alder_ui::layer_surface(
            &window,
            "alder-quick-settings",
            Layer::Overlay,
            &[Edge::Top, Edge::Bottom, Edge::Left, Edge::Right],
        );
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.add_css_class("qs");
        body.set_size_request(width, -1);
        body.set_halign(gtk::Align::End);
        body.set_valign(gtk::Align::End);
        body.set_margin_end(gap);
        body.set_margin_bottom(gap);
        body.set_vexpand(true);
        body.set_hexpand(true);
        let veil = gtk::Box::new(gtk::Orientation::Vertical, 0);
        veil.append(&body);
        window.set_child(Some(&veil));

        let p = Rc::new(Panel {
            window,
            body,
            mode: gio::SimpleAction::new_stateful(
                "mode",
                Some(glib::VariantTy::STRING),
                &"hidden".to_variant(),
            ),
            sys: System::connect(),
            fixture: cfg!(feature = "fixture")
                && std::env::var("ALDER_QS_FIXTURE").is_ok_and(|v| v == "1"),
            open: Cell::new(false),
            dragging: Cell::new(false),
            last: RefCell::default(),
            tiles: RefCell::default(),
            following: RefCell::default(),
            dark: Cell::new(None),
            editing: Cell::new(false),
            session: crate::session::Session::connect(),
        });
        p.follow_style();
        p.follow_tiles();

        // A click outside the panel closes it; one on the panel does not.
        // The veil closes the panel on a click outside it. The test is where the click landed: a
        // gesture on the panel that claimed the sequence would also cancel the buttons' own
        // click, so the gear and the arrows never fired (#713).
        let outside = gtk::GestureClick::new();
        let pc = p.clone();
        let veil_for = veil.clone();
        outside.connect_released(move |_, _, x, y| {
            let on_panel = pc
                .body
                .compute_bounds(&veil_for)
                .is_some_and(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
            if !on_panel {
                pc.set_open(false);
            }
        });
        veil.add_controller(outside);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let pc = p.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                pc.set_open(false);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        p.window.add_controller(keys);

        if let Some(s) = &p.sys {
            let pc = p.clone();
            s.watch(move || {
                let pc = pc.clone();
                glib::idle_add_local_once(move || pc.refresh());
            });
        }
        // A fixture shot of the edit view (the shot tool cannot click).
        #[cfg(feature = "fixture")]
        if p.fixture && std::env::var_os("ALDER_QS_EDIT").is_some() {
            p.editing.set(true);
        }
        if let Some(s) = &p.session {
            let pc = p.clone();
            s.watch(move || {
                let pc = pc.clone();
                glib::idle_add_local_once(move || pc.refresh());
            });
        }
        p
    }

    /// Follow the desk's style for the Dark style tile: asked once, then told when it changes.
    fn follow_style(self: &Rc<Self>) {
        self.dark
            .set(alder_ui::appearance::current().map(|a| a.dark()));
        let pc = self.clone();
        alder_ui::appearance::watch(move |a| {
            pc.dark.set(Some(a.dark()));
            pc.refresh();
        });
    }

    pub fn mode_action(&self) -> &gio::SimpleAction {
        &self.mode
    }

    pub fn toggle(self: &Rc<Self>) {
        self.set_open(!self.open.get());
    }

    fn set_open(self: &Rc<Self>, open: bool) {
        self.open.set(open);
        self.mode
            .set_state(&(if open { "open" } else { "hidden" }).to_variant());
        if !open {
            self.editing.set(false);
        }
        if open {
            self.refresh();
            self.window.set_keyboard_mode(KeyboardMode::Exclusive);
            self.window.present();
        } else {
            self.window.set_keyboard_mode(KeyboardMode::None);
            self.window.set_visible(false);
        }
    }

    fn readings(&self) -> Readings {
        #[cfg(feature = "fixture")]
        {
            if self.fixture {
                return Readings::fixture();
            }
        }
        Readings::read(&self.sys)
    }

    /// Re-read the machine and redraw, unless closed or mid-drag.
    /// Read the tiles from `desk.toml` and follow the file: an open panel redraws.
    fn follow_tiles(self: &Rc<Self>) {
        use alder_config::{ConfigStore, areas::desk};
        let store = alder_config_gio::Store::open();
        let (config, _diagnostics) = store.get(&desk::SCHEMA);
        *self.tiles.borrow_mut() = alder_shell_model::desk::tiles(&config);
        let p = Rc::downgrade(self);
        let followed = store.follow(&desk::SCHEMA, move |update| {
            let Some(p) = p.upgrade() else { return };
            *p.tiles.borrow_mut() = alder_shell_model::desk::tiles(&update.config);
            p.refresh();
        });
        *self.following.borrow_mut() = Some(followed);
    }

    fn refresh(self: &Rc<Self>) {
        if !self.open.get() || self.dragging.get() {
            return;
        }
        let r = self.readings();
        self.draw(&r);
        *self.last.borrow_mut() = Some(r);
    }

    /// Change something, then show what the machine now says (a moment later: NetworkManager and
    /// BlueZ answer a property write before the state settles).
    fn act(self: &Rc<Self>, f: impl FnOnce(&System) + 'static) {
        if !self.fixture
            && let Some(s) = &self.sys
        {
            f(s);
        }
        let p = self.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || p.refresh());
        self.refresh();
    }

    fn draw(self: &Rc<Self>, r: &Readings) {
        while let Some(c) = self.body.first_child() {
            self.body.remove(&c);
        }
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        content.add_css_class("qs-body");
        if self.editing.get() {
            self.draw_edit(&content);
            self.body.append(&content);
            return;
        }

        // ---- tiles ----
        let grid = gtk::Grid::new();
        grid.set_column_homogeneous(true);
        grid.set_column_spacing(10);
        grid.set_row_spacing(14);
        let wifi_on = matches!(r.wifi, Wifi::On { .. });
        let bt_on = matches!(r.bluetooth, Bluetooth::On { .. });
        let cur = r.profile;
        let dark = self.dark.get();
        let (dnd, night) = if self.fixture {
            (Some(true), NightLight::On)
        } else {
            self.session
                .as_ref()
                .map(|s| (s.dnd(), s.night_light()))
                .unwrap_or((None, NightLight::Absent))
        };
        let offered = self
            .sys
            .as_ref()
            .map(System::profiles_offered)
            .unwrap_or_default();
        let offered = if offered.is_empty() {
            Profile::ALL.to_vec()
        } else {
            offered
        };
        let mut all: Vec<Offer> = vec![
            (
                QuickTile::Wifi,
                wifi_tile(&r.wifi),
                Box::new(move |p| p.act(move |s| s.set_wifi(!wifi_on))),
                "kcm_networkmanagement",
            ),
            (
                QuickTile::Bluetooth,
                bluetooth_tile(&r.bluetooth),
                Box::new(move |p| p.act(move |s| s.set_bluetooth(!bt_on))),
                "kcm_bluetooth",
            ),
            (
                QuickTile::DoNotDisturb,
                dnd_tile(dnd),
                Box::new(move |p| {
                    if let Some(s) = &p.session {
                        s.set_dnd(dnd != Some(true));
                    }
                }),
                "kcm_notifications",
            ),
            (
                QuickTile::NightLight,
                night_light_tile(night),
                Box::new(move |p| {
                    if let Some(s) = &p.session {
                        s.set_night_light_paused(night == NightLight::On);
                    }
                }),
                "kcm_nightlight",
            ),
            (
                QuickTile::DarkStyle,
                dark_style_tile(dark),
                Box::new(move |_| {
                    alder_ui::appearance::set_style(if dark == Some(true) {
                        "light"
                    } else {
                        "dark"
                    });
                }),
                "kcm_colors",
            ),
            (
                QuickTile::PowerProfile,
                profile_tile(cur),
                Box::new(move |p| {
                    if let Some(c) = cur {
                        let next = c.next_in(&offered);
                        p.act(move |s| s.set_profile(next));
                    }
                }),
                "kcm_powerdevilprofilesconfig",
            ),
        ];
        let mut tiles = Vec::new();
        for wanted in self.tiles.borrow().iter() {
            if let Some(at) = all.iter().position(|t| t.0 == *wanted) {
                let (_, tile, on_toggle, page) = all.remove(at);
                tiles.push((tile, on_toggle, page));
            }
        }
        for (i, (tile, on_toggle, page)) in tiles.into_iter().enumerate() {
            let col = gtk::Box::new(gtk::Orientation::Vertical, 6);
            let t = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            t.add_css_class("qtile");
            if tile.active {
                t.add_css_class("on");
            }
            if !tile.available {
                t.add_css_class("off");
            }
            let main = gtk::Button::new();
            main.add_css_class("qt-main");
            main.set_hexpand(true);
            let ic = gtk::Image::from_icon_name(tile.icon);
            ic.set_pixel_size(18);
            main.set_child(Some(&ic));
            main.set_sensitive(tile.available);
            let pc = self.clone();
            main.connect_clicked(move |_| on_toggle(&pc));
            let chev = gtk::Button::new();
            chev.add_css_class("qt-chev");
            chev.set_child(Some(&gtk::Image::from_icon_name("go-next-symbolic")));
            let pc = self.clone();
            chev.connect_clicked(move |_| {
                open_settings(page);
                pc.set_open(false);
            });
            t.append(&main);
            t.append(&chev);
            let label = gtk::Label::new(Some(&tile.label));
            label.add_css_class("qt-label");
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_max_width_chars(14);
            col.append(&t);
            col.append(&label);
            // Three to a row (05-quick-settings): a fourth starts the next row.
            let (row, column) = (i / 3, i % 3);
            grid.attach(
                &col,
                i32::try_from(column).unwrap_or(0),
                i32::try_from(row).unwrap_or(0),
                1,
                1,
            );
        }
        content.append(&grid);

        // ---- media card: only while a player has something to show ----
        let players = if self.fixture {
            vec![Player {
                bus: String::new(),
                playing: true,
                title: "Weightless".into(),
                artist: "Marconi Union".into(),
            }]
        } else {
            self.session
                .as_ref()
                .map(|s| s.players())
                .unwrap_or_default()
        };
        if let Some(card) = media_card(&players) {
            content.append(&self.media_card(card));
        }

        // ---- brightness: only where the screen has a backlight to set ----
        let bright = if self.fixture {
            Some(60)
        } else {
            self.session.as_ref().and_then(|s| s.brightness())
        };
        if let Some(percent) = bright {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            row.add_css_class("qs-sl");
            let sun = gtk::Image::from_icon_name("display-brightness-symbolic");
            sun.add_css_class("qs-end");
            let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, 100.0, 1.0);
            scale.set_hexpand(true);
            scale.set_draw_value(false);
            scale.set_value(f64::from(percent));
            let pc = self.clone();
            scale.connect_value_changed(move |s| {
                pc.dragging.set(true);
                if !pc.fixture
                    && let Some(sess) = &pc.session
                {
                    sess.set_brightness(volume_from(s.value()));
                }
                let pc = pc.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                    pc.dragging.set(false);
                });
            });
            // The volume row has an arrow at its end: leave its room so the two sliders line up.
            let room = gtk::Button::new();
            room.add_css_class("qs-end");
            room.set_child(Some(&gtk::Image::from_icon_name("go-next-symbolic")));
            room.set_opacity(0.0);
            room.set_sensitive(false);
            row.append(&sun);
            row.append(&scale);
            row.append(&room);
            content.append(&row);
        }

        // ---- volume ----
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.add_css_class("qs-sl");
        let mute = gtk::Button::new();
        mute.add_css_class("qs-end");
        mute.set_child(Some(&gtk::Image::from_icon_name(r.volume.icon())));
        let pc = self.clone();
        mute.connect_clicked(move |_| {
            if !pc.fixture {
                alder_system::toggle_mute();
            }
            pc.refresh();
        });
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        scale.set_hexpand(true);
        scale.set_draw_value(false);
        scale.set_value(f64::from(r.volume.percent));
        let pc = self.clone();
        let fixture = self.fixture;
        scale.connect_value_changed(move |s| {
            pc.dragging.set(true);
            if !fixture {
                alder_system::set_volume(volume_from(s.value()));
            }
            let pc = pc.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                pc.dragging.set(false);
            });
        });
        let chev = self.output_chooser();
        row.append(&mute);
        row.append(&scale);
        row.append(&chev);
        content.append(&row);
        self.body.append(&content);

        // ---- footer: battery, Settings, power ----
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        foot.add_css_class("qs-foot");
        if let Some(b) = r.battery {
            let (pct, rest) = b.lines();
            foot.append(&gtk::Image::from_icon_name(b.icon()));
            let p = gtk::Label::new(Some(&pct));
            p.add_css_class("pct");
            foot.append(&p);
            foot.append(&gtk::Label::new(Some(&rest)));
        } else {
            foot.append(&gtk::Image::from_icon_name("battery-full-charged-symbolic"));
            foot.append(&gtk::Label::new(Some("On mains power")));
        }
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        foot.append(&spacer);
        let settings = gtk::Button::new();
        settings.add_css_class("tool");
        settings.set_child(Some(&gtk::Image::from_icon_name("emblem-system-symbolic")));
        settings.set_tooltip_text(Some("Settings"));
        let pc = self.clone();
        settings.connect_clicked(move |_| {
            open_settings("");
            pc.set_open(false);
        });
        foot.append(&settings);
        let edit = gtk::Button::new();
        edit.add_css_class("tool");
        edit.set_child(Some(&gtk::Image::from_icon_name("document-edit-symbolic")));
        edit.set_tooltip_text(Some("Edit tiles"));
        let pc = self.clone();
        edit.connect_clicked(move |_| {
            pc.editing.set(true);
            pc.refresh();
        });
        foot.append(&edit);
        foot.append(&self.power_button());
        self.body.append(&foot);
    }

    /// The edit view: the shown tiles in order with arrows and Hide, the others with Add, and Done.
    /// Every change is written to `desk.toml` at once and the panel redraws from the file.
    fn draw_edit(self: &Rc<Self>, content: &gtk::Box) {
        let shown = self.tiles.borrow().clone();
        let head = gtk::Label::new(Some("Edit tiles"));
        head.add_css_class("m-title");
        head.set_xalign(0.0);
        content.append(&head);
        let row = |tile: QuickTile| {
            let r = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            let l = gtk::Label::new(Some(tile.name()));
            l.set_xalign(0.0);
            l.set_hexpand(true);
            r.append(&l);
            r
        };
        let button = |label: &str, icon: Option<&str>| {
            let b = match icon {
                Some(i) => gtk::Button::from_icon_name(i),
                None => gtk::Button::with_label(label),
            };
            b.add_css_class("qs-end");
            b.set_tooltip_text(Some(label));
            b
        };
        for tile in shown.iter().copied() {
            let r = row(tile);
            for (label, icon, next) in [
                (
                    "Move earlier",
                    "go-up-symbolic",
                    shifted(&shown, tile, Shift::Earlier),
                ),
                (
                    "Move later",
                    "go-down-symbolic",
                    shifted(&shown, tile, Shift::Later),
                ),
                ("Hide", "list-remove-symbolic", hidden_from(&shown, tile)),
            ] {
                let b = button(label, Some(icon));
                let pc = self.clone();
                b.connect_clicked(move |_| pc.save_tiles(&next));
                r.append(&b);
            }
            content.append(&r);
        }
        for tile in not_shown(&shown) {
            let r = row(tile);
            r.add_css_class("dim");
            let b = button("Add", Some("list-add-symbolic"));
            let (pc, next) = (self.clone(), shown_with(&shown, tile));
            b.connect_clicked(move |_| pc.save_tiles(&next));
            r.append(&b);
            content.append(&r);
        }
        let done = gtk::Button::with_label("Done");
        done.add_css_class("qs-menu-item");
        let pc = self.clone();
        done.connect_clicked(move |_| {
            pc.editing.set(false);
            pc.refresh();
        });
        content.append(&done);
    }

    /// Writes the tile list to `desk.toml`. The panel follows the file, so it redraws from what
    /// was written; a refusal is logged and the list stays as it was.
    fn save_tiles(self: &Rc<Self>, next: &[QuickTile]) {
        use alder_config::{ConfigStore, Value, areas::desk};
        let value = Value::List(
            next.iter()
                .map(|t| Value::Text(t.id().to_owned()))
                .collect(),
        );
        if self.fixture {
            *self.tiles.borrow_mut() = next.to_vec();
            self.refresh();
            return;
        }
        let store = alder_config_gio::Store::open();
        match store.set(&desk::SCHEMA, &desk::QUICK_TILES, value) {
            Ok(_) => {}
            Err(e) => tracing::warn!("quick settings tiles: {e:?}"),
        }
    }

    /// The player's card: what it plays and the three transport buttons.
    fn media_card(self: &Rc<Self>, p: &Player) -> gtk::Box {
        let card = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        card.add_css_class("qs-media");
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        let title = gtk::Label::new(Some(&p.title));
        title.add_css_class("m-title");
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        text.append(&title);
        if !p.artist.is_empty() {
            let artist = gtk::Label::new(Some(&p.artist));
            artist.add_css_class("m-artist");
            artist.set_xalign(0.0);
            artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
            text.append(&artist);
        }
        card.append(&text);
        let buttons = [
            ("media-skip-backward-symbolic", "Previous", "Previous"),
            (
                if p.playing {
                    "media-playback-pause-symbolic"
                } else {
                    "media-playback-start-symbolic"
                },
                if p.playing { "Pause" } else { "Play" },
                "PlayPause",
            ),
            ("media-skip-forward-symbolic", "Next", "Next"),
        ];
        for (icon, tip, method) in buttons {
            let b = gtk::Button::from_icon_name(icon);
            b.add_css_class("qs-end");
            b.set_tooltip_text(Some(tip));
            let (pc, bus) = (self.clone(), p.bus.clone());
            b.connect_clicked(move |_| {
                if !pc.fixture
                    && let Some(s) = &pc.session
                {
                    s.player_command(&bus, method);
                }
            });
            card.append(&b);
        }
        card
    }

    /// The arrow beside the volume: a list of the audio outputs to choose from, and the sound
    /// settings below it. With no outputs to list (or in the fixture) it opens the settings.
    fn output_chooser(self: &Rc<Self>) -> gtk::MenuButton {
        let mb = gtk::MenuButton::new();
        mb.add_css_class("qs-end");
        mb.set_icon_name("go-next-symbolic");
        mb.set_tooltip_text(Some("Sound output"));
        let pop = gtk::Popover::new();
        pop.add_css_class("qs-menu");
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let sinks = if self.fixture {
            vec![
                alder_system::Sink {
                    id: 1,
                    name: "Speakers".into(),
                    default: true,
                },
                alder_system::Sink {
                    id: 2,
                    name: "WH-1000XM5".into(),
                    default: false,
                },
            ]
        } else {
            alder_system::sinks()
        };
        for sink in sinks {
            let label = if sink.default {
                format!("\u{2713}  {}", sink.name)
            } else {
                format!("     {}", sink.name)
            };
            let b = gtk::Button::with_label(&label);
            b.add_css_class("qs-menu-item");
            if let Some(l) = b.child().and_then(|c| c.downcast::<gtk::Label>().ok()) {
                l.set_xalign(0.0);
            }
            let pc = self.clone();
            b.connect_clicked(move |_| {
                if !pc.fixture {
                    alder_system::set_default_sink(sink.id);
                }
                pc.refresh();
                pc.set_open(false);
            });
            list.append(&b);
        }
        let more = gtk::Button::with_label("Sound settings");
        more.add_css_class("qs-menu-item");
        let pc = self.clone();
        more.connect_clicked(move |_| {
            open_settings("kcm_pulseaudio");
            pc.set_open(false);
        });
        list.append(&more);
        pop.set_child(Some(&list));
        mb.set_popover(Some(&pop));
        mb
    }

    fn power_button(self: &Rc<Self>) -> gtk::MenuButton {
        let mb = gtk::MenuButton::new();
        mb.add_css_class("tool");
        mb.set_child(Some(&gtk::Image::from_icon_name(
            "system-shutdown-symbolic",
        )));
        mb.set_tooltip_text(Some("Power"));
        let pop = gtk::Popover::new();
        pop.add_css_class("qs-menu");
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        type Action = fn(&System);
        let items: [(&str, Action); 5] = [
            ("Lock", System::lock),
            ("Sleep", System::suspend),
            ("Restart", System::reboot),
            ("Shut down", System::power_off),
            ("Log out", System::log_out),
        ];
        for (label, f) in items {
            let b = gtk::Button::with_label(label);
            b.add_css_class("qs-menu-item");
            let pc = self.clone();
            b.connect_clicked(move |_| {
                pc.set_open(false);
                if !pc.fixture
                    && let Some(s) = &pc.sys
                {
                    f(s);
                }
            });
            list.append(&b);
        }
        pop.set_child(Some(&list));
        mb.set_popover(Some(&pop));
        mb
    }
}

fn volume_from(v: f64) -> u8 {
    (0..=100u8)
        .find(|n| f64::from(*n) >= v.round())
        .unwrap_or(100)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::open::{FakeLauncher, LaunchError};

    #[test]
    fn the_gear_opens_settings_and_an_arrow_opens_its_page() {
        let l = FakeLauncher::new();
        open_with(&l, "");
        open_with(&l, "kcm_pulseaudio");
        assert_eq!(
            l.launched(),
            vec![
                Launch::Activate(AppId::new("systemsettings")),
                Launch::Activate(AppId::new("kcm_pulseaudio")),
            ]
        );
    }

    #[test]
    fn a_launch_that_fails_does_not_panic_or_stop_the_next() {
        let l = FakeLauncher::new();
        l.fail_next(LaunchError::NotInstalled(AppId::new("systemsettings")));
        open_with(&l, "");
        open_with(&l, "");
        assert_eq!(l.launched().len(), 1);
    }
}
