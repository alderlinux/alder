//! The panel's widgets. Readings in, widgets out; every click calls `alder-system` and re-reads.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use alder_apps::door::{Door, DoorApp, SettingsPage};
use alder_apps::open::{Launch, Launcher};
use alder_domain::AppId;
use alder_shell_model::desk::{QuickTile, Shift, hidden_from, not_shown, shifted, shown_with};
use alder_shell_model::quick::{
    Battery, Bluetooth, NightLight, Playback, Player, Press, Profile, Tile, Volume, Wifi,
    bluetooth_tile, dark_style_tile, dnd_tile, local_art, media_card, night_light_tile,
    no_cover_icon, profile_tile, wifi_tile,
};
use alder_system::System;
use alder_view::{IconName, icon_name};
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
                percent: 64,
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

/// A tile as drawn: which, how it looks, and what switching it does.
type Offer = (QuickTile, Tile, Switch);

/// What switching a tile does.
type Switch = Box<dyn Fn(&Rc<Panel>)>;

/// The panel's sizes, all from the tokens (`shell.qs-*`).
#[derive(Clone, Copy, Default)]
struct Sizes {
    section_gap: i32,
    row_gap: i32,
    column_gap: i32,
    label_gap: i32,
    tile_icon: i32,
    chevron: i32,
    slider_gap: i32,
    slider_icon: i32,
    art: i32,
    media_gap: i32,
    media_icon: i32,
    play_icon: i32,
    foot_icon: i32,
    tool_icon: i32,
    edit_icon: i32,
}

impl Sizes {
    fn of(t: &alder_tokens::Tokens) -> Sizes {
        let px = |name: &str| t.shell(name) as i32;
        Sizes {
            section_gap: px("qs-section-gap"),
            row_gap: px("qs-row-gap"),
            column_gap: px("qs-column-gap"),
            label_gap: px("qs-label-gap"),
            tile_icon: px("qs-tile-icon"),
            chevron: px("qs-chevron"),
            slider_gap: px("qs-slider-gap"),
            slider_icon: px("qs-slider-icon"),
            art: px("qs-media-art"),
            media_gap: t.space("3").unwrap_or(0.0) as i32,
            media_icon: px("qs-media-icon"),
            play_icon: px("qs-media-play-icon"),
            foot_icon: px("qs-foot-icon"),
            tool_icon: px("qs-tool-icon"),
            edit_icon: px("qs-edit-icon"),
        }
    }
}

pub struct Panel {
    window: gtk::Window,
    body: gtk::Box,
    /// The media card's own surface, above the panel; empty and hidden with nothing playing.
    media: gtk::Box,
    sizes: Sizes,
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

/// A glyph from Alder's icon set at the size `05-quick-settings` draws it.
fn glyph(name: &IconName, px: i32) -> gtk::Image {
    let image = alder_ui::widgets::icon(name);
    image.set_pixel_size(px);
    image
}

/// The Settings launch a control asks for: the Settings window for the gear, or a specific
/// Settings page through the door (`alder-settings --page <id>`) for a tile's arrow or sound
/// settings.
fn settings_launch(page: &str) -> Launch {
    if page.is_empty() {
        return Launch::Activate(DoorApp::Settings.app_id());
    }
    let door_page = match page {
        "kcm_networkmanagement" | "network" => Some("network"),
        "kcm_bluetooth" | "bluetooth" => Some("bluetooth"),
        "kcm_powerdevilprofilesconfig" | "power" => Some("power"),
        "kcm_nightlight" | "nightlight" | "displays" => Some("displays"),
        "kcm_pulseaudio" | "sound" => Some("sound"),
        other => Some(other),
    };
    if let Some(target) = door_page.and_then(SettingsPage::parse) {
        Launch::Door(Door::Settings(target))
    } else {
        Launch::Activate(AppId::new(page))
    }
}

/// Ask `launcher` for the page. Every attempt is logged, and so is every failure: a control that
/// does nothing must say why (#713).
fn open_with(launcher: &dyn Launcher, page: &str) {
    let launch = settings_launch(page);
    tracing::info!("opening {launch:?}");
    if let Err(e) = launcher.launch(&launch) {
        tracing::warn!("opening {launch:?} failed: {e}");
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
        let media = gtk::Box::new(gtk::Orientation::Vertical, 0);
        media.set_size_request(width, -1);
        media.set_visible(false);
        let stack = gtk::Box::new(gtk::Orientation::Vertical, gap);
        stack.set_halign(gtk::Align::End);
        stack.set_valign(gtk::Align::End);
        stack.set_margin_end(gap);
        stack.set_margin_bottom(gap);
        stack.set_vexpand(true);
        stack.set_hexpand(true);
        stack.append(&media);
        stack.append(&body);
        let veil = gtk::Box::new(gtk::Orientation::Vertical, 0);
        veil.append(&stack);
        window.set_child(Some(&veil));

        let p = Rc::new(Panel {
            window,
            body,
            media,
            sizes: tokens.as_ref().map(Sizes::of).unwrap_or_default(),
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
            let at = gtk::graphene::Point::new(x as f32, y as f32);
            let on_panel = [&pc.body, &pc.media].iter().any(|surface| {
                surface.is_visible()
                    && surface
                        .compute_bounds(&veil_for)
                        .is_some_and(|b| b.contains_point(&at))
            });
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
        while let Some(c) = self.media.first_child() {
            self.media.remove(&c);
        }
        self.media.set_visible(false);
        let sz = self.sizes;
        let content = gtk::Box::new(gtk::Orientation::Vertical, sz.section_gap);
        content.add_css_class("qs-body");
        if self.editing.get() {
            self.draw_edit(&content);
            self.body.append(&content);
            return;
        }

        // ---- tiles ----
        let grid = gtk::Grid::new();
        grid.set_column_homogeneous(true);
        grid.set_column_spacing(u32::try_from(sz.column_gap).unwrap_or(0));
        grid.set_row_spacing(u32::try_from(sz.row_gap).unwrap_or(0));
        let wifi_on = matches!(r.wifi, Wifi::On { .. });
        let bt_on = matches!(r.bluetooth, Bluetooth::On { .. });
        let cur = r.profile;
        let dark = self.dark.get();
        // The mockups' states: `05` has Night light off, `10b` has it on.
        let (dnd, night) = if self.fixture {
            let night = if dark == Some(true) {
                NightLight::On
            } else {
                NightLight::Paused
            };
            (Some(false), night)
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
            ),
            (
                QuickTile::Bluetooth,
                bluetooth_tile(&r.bluetooth),
                Box::new(move |p| p.act(move |s| s.set_bluetooth(!bt_on))),
            ),
            (
                QuickTile::DoNotDisturb,
                dnd_tile(dnd),
                Box::new(move |p| {
                    if let Some(s) = &p.session {
                        s.set_dnd(dnd != Some(true));
                    }
                }),
            ),
            (
                QuickTile::NightLight,
                night_light_tile(night),
                Box::new(move |p| {
                    if let Some(s) = &p.session {
                        s.set_night_light_paused(night == NightLight::On);
                    }
                }),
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
            ),
        ];
        let mut tiles = Vec::new();
        let wanted_tiles = self.tiles.borrow().clone();
        for wanted in &wanted_tiles {
            if let Some(at) = all.iter().position(|t| t.0 == *wanted) {
                let (_, tile, switch) = all.remove(at);
                tiles.push((tile, switch));
            }
        }
        for (i, (tile, switch)) in tiles.into_iter().enumerate() {
            let col = self.tile(&tile, switch);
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

        // ---- media card: its own surface, only while a player has something to show ----
        let players = if self.fixture {
            fixture_players()
        } else {
            self.session
                .as_ref()
                .map(|s| s.players())
                .unwrap_or_default()
        };
        if let Some(player) = media_card(&players) {
            let progress = if self.fixture {
                Some(0.42)
            } else {
                self.session
                    .as_ref()
                    .and_then(|s| s.player_progress(&player.bus))
            };
            self.media.append(&self.media_card(player, progress));
            self.media.set_visible(true);
        }

        // The two sliders sit on each other, one row each.
        let sliders = gtk::Box::new(gtk::Orientation::Vertical, 0);

        // ---- brightness: only where the screen has a backlight to set ----
        let bright = if self.fixture {
            Some(78)
        } else {
            self.session.as_ref().and_then(|s| s.brightness())
        };
        if let Some(percent) = bright {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, sz.slider_gap);
            row.add_css_class("qs-sl");
            row.add_css_class("qs-bright");
            let sun = glyph(&icon_name!("sun"), sz.slider_icon);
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
            row.append(&sun);
            row.append(&scale);
            sliders.append(&row);
        }

        // ---- volume ----
        let row = gtk::Box::new(gtk::Orientation::Horizontal, sz.slider_gap);
        row.add_css_class("qs-sl");
        let mute = gtk::Button::new();
        mute.add_css_class("qs-mute");
        mute.set_child(Some(&glyph(&r.volume.icon(), sz.slider_icon)));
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
        chev.set_valign(gtk::Align::Center);
        row.append(&chev);
        sliders.append(&row);
        content.append(&sliders);
        self.body.append(&content);

        // ---- footer: battery, Settings, power ----
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        foot.add_css_class("qs-foot");
        if let Some(b) = r.battery {
            let (pct, rest) = b.lines();
            foot.append(&glyph(&b.icon(), sz.foot_icon));
            let p = gtk::Label::new(Some(&pct));
            p.add_css_class("pct");
            foot.append(&p);
            foot.append(&gtk::Label::new(Some(&rest)));
        } else {
            foot.append(&glyph(&icon_name!("zap"), sz.tool_icon));
            foot.append(&gtk::Label::new(Some("On mains power")));
        }
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        foot.append(&spacer);
        let settings = gtk::Button::new();
        settings.add_css_class("tool");
        settings.set_child(Some(&glyph(&icon_name!("settings"), sz.tool_icon)));
        settings.set_tooltip_text(Some("Settings"));
        let pc = self.clone();
        settings.connect_clicked(move |_| {
            open_settings("");
            pc.set_open(false);
        });
        let edit = gtk::Button::new();
        edit.add_css_class("tool");
        edit.set_child(Some(&glyph(&icon_name!("pencil"), sz.edit_icon)));
        edit.set_tooltip_text(Some("Edit tiles"));
        let pc = self.clone();
        edit.connect_clicked(move |_| {
            pc.editing.set(true);
            pc.refresh();
        });
        foot.append(&edit);
        foot.append(&settings);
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
        let button = |label: &str, icon: IconName| {
            let b = gtk::Button::new();
            b.set_child(Some(&glyph(&icon, 16)));
            b.add_css_class("qs-end");
            b.set_tooltip_text(Some(label));
            b
        };
        for tile in shown.iter().copied() {
            let r = row(tile);
            for (label, icon, next) in [
                (
                    "Move earlier",
                    icon_name!("chevron-up"),
                    shifted(&shown, tile, Shift::Earlier),
                ),
                (
                    "Move later",
                    icon_name!("chevron-down"),
                    shifted(&shown, tile, Shift::Later),
                ),
                ("Hide", icon_name!("minus"), hidden_from(&shown, tile)),
            ] {
                let b = button(label, icon);
                let pc = self.clone();
                b.connect_clicked(move |_| pc.save_tiles(&next));
                r.append(&b);
            }
            content.append(&r);
        }
        for tile in not_shown(&shown) {
            let r = row(tile);
            r.add_css_class("dim");
            let b = button("Add", icon_name!("plus"));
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

    /// One tile and its label, with the arrow segment where the model gives it one.
    fn tile(self: &Rc<Self>, tile: &Tile, switch: Switch) -> gtk::Box {
        let sz = self.sizes;
        let col = gtk::Box::new(gtk::Orientation::Vertical, sz.label_gap);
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
        main.set_child(Some(&glyph(&tile.icon, sz.tile_icon)));
        main.set_sensitive(tile.available);
        main.set_tooltip_text(Some(&tile.label));
        let (pc, press) = (self.clone(), tile.press);
        main.connect_clicked(move |_| match press {
            Press::Toggle => switch(&pc),
            Press::Open(page) => {
                open_settings(page);
                pc.set_open(false);
            }
        });
        t.append(&main);
        if let Some(page) = tile.arrow {
            let chev = gtk::Button::new();
            chev.add_css_class("qt-chev");
            chev.set_child(Some(&glyph(&icon_name!("chevron-right"), sz.chevron)));
            let pc = self.clone();
            chev.connect_clicked(move |_| {
                open_settings(page);
                pc.set_open(false);
            });
            t.append(&chev);
        } else {
            main.add_css_class("solo");
        }
        let label = gtk::Label::new(Some(&tile.label));
        label.add_css_class("qt-label");
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_max_width_chars(14);
        col.append(&t);
        col.append(&label);
        col
    }

    /// The player's card: its cover, what it plays, the three transport buttons, and a thin
    /// 2px copper progress rail along the bottom when playback position is known.
    fn media_card(self: &Rc<Self>, p: &Player, progress: Option<f64>) -> gtk::Box {
        let sz = self.sizes;
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("qs-media");
        card.set_overflow(gtk::Overflow::Hidden);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, sz.media_gap);
        row.add_css_class("qs-media-row");
        row.append(&cover(&p.art, sz));
        let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        let line = |words: &str, class: &str| {
            let l = gtk::Label::new(Some(words));
            l.add_css_class(class);
            l.set_xalign(0.0);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            // A long title is cut short; it never widens the card.
            l.set_max_width_chars(1);
            l.set_hexpand(true);
            l
        };
        text.append(&line(&p.title, "m-title"));
        if !p.artist.is_empty() {
            text.append(&line(&p.artist, "m-artist"));
        }
        row.append(&text);
        let playing = p.playback == Playback::Playing;
        let buttons = [
            (icon_name!("skip-back"), "Previous", "Previous"),
            (
                if playing {
                    icon_name!("pause")
                } else {
                    icon_name!("play")
                },
                if playing { "Pause" } else { "Play" },
                "PlayPause",
            ),
            (icon_name!("skip-forward"), "Next", "Next"),
        ];
        let transport = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        for (icon, tip, method) in buttons {
            let b = gtk::Button::new();
            let main = method == "PlayPause";
            let px = if main { sz.play_icon } else { sz.media_icon };
            b.set_child(Some(&glyph(&icon, px)));
            if main {
                b.add_css_class("play");
            }
            b.set_valign(gtk::Align::Center);
            b.set_tooltip_text(Some(tip));
            let (pc, bus) = (self.clone(), p.bus.clone());
            b.connect_clicked(move |_| {
                if !pc.fixture
                    && let Some(s) = &pc.session
                {
                    s.player_command(&bus, method);
                }
            });
            transport.append(&b);
        }
        row.append(&transport);
        card.append(&row);
        if let Some(fraction) = progress {
            let bar = gtk::ProgressBar::new();
            bar.add_css_class("qs-media-progress");
            bar.set_fraction(fraction.clamp(0.0, 1.0));
            bar.set_hexpand(true);
            card.append(&bar);
        }
        card
    }

    /// The arrow beside the volume: a list of the audio outputs to choose from, and the sound
    /// settings below it. With no outputs to list (or in the fixture) it opens the settings.
    fn output_chooser(self: &Rc<Self>) -> gtk::MenuButton {
        let mb = gtk::MenuButton::new();
        mb.add_css_class("qs-end");
        mb.set_child(Some(&glyph(
            &icon_name!("chevron-right"),
            self.sizes.media_icon,
        )));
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
            open_settings("sound");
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
        mb.set_child(Some(&glyph(&icon_name!("power"), self.sizes.tool_icon)));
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

/// The mockup's track. Its cover is a picture named by `ALDER_QS_ART`; without one the card shows
/// the no-cover tile.
#[cfg(feature = "fixture")]
fn fixture_players() -> Vec<Player> {
    // A shot of the panel with nothing playing.
    if std::env::var_os("ALDER_QS_SILENT").is_some() {
        return Vec::new();
    }
    vec![Player {
        bus: String::new(),
        playback: Playback::Playing,
        title: "Low Tide".into(),
        artist: "Marsh Hours \u{b7} Fenland".into(),
        art: std::env::var("ALDER_QS_ART")
            .map(|p| format!("file://{p}"))
            .unwrap_or_default(),
    }]
}

#[cfg(not(feature = "fixture"))]
fn fixture_players() -> Vec<Player> {
    Vec::new()
}

/// The largest cover file the panel reads: the player names the path, so it is bounded.
const COVER_LIMIT: u64 = 16 * 1024 * 1024;

fn cover_texture(url: &str) -> Option<gdk::Texture> {
    let path = gio::File::for_uri(local_art(url)?).path()?;
    let meta = std::fs::metadata(&path).ok()?;
    // A regular file only: a pipe or a device would hold the panel.
    if !meta.is_file() || meta.len() > COVER_LIMIT {
        return None;
    }
    gdk::Texture::from_filename(&path)
        .inspect_err(|e| tracing::debug!("cover art: {e}"))
        .ok()
}

/// The square at the start of the media card: the cover, cut to fill it, or a note glyph.
fn cover(url: &str, sz: Sizes) -> gtk::Overlay {
    let tile = gtk::Box::new(gtk::Orientation::Vertical, 0);
    tile.add_css_class("art");
    tile.set_size_request(sz.art, sz.art);
    let frame = gtk::Overlay::new();
    frame.set_child(Some(&tile));
    frame.set_valign(gtk::Align::Center);
    frame.set_halign(gtk::Align::Start);
    // An overlay is not measured, so a large picture cannot grow the card.
    if let Some(texture) = cover_texture(url) {
        let picture = gtk::Picture::for_paintable(&texture);
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.add_css_class("art");
        picture.set_overflow(gtk::Overflow::Hidden);
        frame.add_overlay(&picture);
    } else {
        let note = glyph(&no_cover_icon(), sz.foot_icon);
        note.set_halign(gtk::Align::Center);
        note.set_valign(gtk::Align::Center);
        frame.add_overlay(&note);
    }
    frame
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
        open_with(&l, "kcm_networkmanagement");
        open_with(&l, "kcm_bluetooth");
        open_with(&l, "kcm_powerdevilprofilesconfig");
        open_with(&l, "kcm_nightlight");
        open_with(&l, "nightlight");
        open_with(&l, "kcm_pulseaudio");
        open_with(&l, "sound");
        let door = |page| Launch::Door(Door::Settings(SettingsPage::parse(page).unwrap()));
        assert_eq!(
            l.launched(),
            vec![
                Launch::Activate(AppId::new("dev.alderlinux.Settings")),
                door("network"),
                door("bluetooth"),
                door("power"),
                door("displays"),
                door("displays"),
                door("sound"),
                door("sound"),
            ]
        );
    }

    #[test]
    fn a_launch_that_fails_does_not_panic_or_stop_the_next() {
        let l = FakeLauncher::new();
        l.fail_next(LaunchError::NotInstalled(AppId::new(
            "dev.alderlinux.Settings",
        )));
        open_with(&l, "");
        open_with(&l, "");
        assert_eq!(l.launched().len(), 1);
    }
}
