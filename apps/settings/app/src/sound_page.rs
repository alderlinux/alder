//! The Sound page as widgets (`21d`, `21e`): built from the model's view, and brought up to date
//! in place while only its numbers move, so a slider being dragged and the level meter are not
//! rebuilt under the person.

use std::cell::Cell;
use std::rc::Rc;

use alder_settings_model::Event;
use alder_settings_model::sound::{AppRow, Balance, DeviceRow, Side, Sound, SoundEvent, VolumeRow};
use alder_tokens::Tokens;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;

use crate::pages::{self, Send, focus_name, icon, text};

/// The controls whose values move.
pub struct Live {
    /// The page these widgets were built for, without its numbers.
    shape: Sound,
    /// Set while this code moves a control, so that it is not heard as the person's.
    syncing: Rc<Cell<bool>>,
    volume: Option<Slider>,
    input_volume: Option<Slider>,
    level: Option<gtk::ProgressBar>,
    balance: Option<(gtk::Scale, gtk::Label)>,
    apps: Vec<Slider>,
}

struct Slider {
    scale: gtk::Scale,
    percent: gtk::Label,
    glyph: Option<gtk::Button>,
}

impl Slider {
    fn set(&self, row: &VolumeRow) {
        self.scale.set_value(f64::from(row.percent));
        self.percent.set_label(&format!("{}%", row.percent));
        if let Some(glyph) = &self.glyph {
            glyph.set_child(Some(&icon(row.icon.as_str())));
        }
    }
}

/// The view with every number that moves set to nothing: what decides the widgets.
fn shape(view: &Sound) -> Sound {
    let mut shape = view.clone();
    let quiet = |row: &mut VolumeRow| {
        row.percent = 0;
        row.muted = false;
        row.icon = view_icon();
    };
    shape.volume.iter_mut().for_each(quiet);
    shape.input_volume.iter_mut().for_each(quiet);
    shape.apps.iter_mut().for_each(|a| quiet(&mut a.volume));
    shape.level = shape.level.map(|_| 0);
    shape.balance = shape.balance.map(|_| Balance::CENTRE);
    shape
}

/// Any one icon name, so that two shapes compare equal whatever their glyphs.
fn view_icon() -> alder_view::IconName {
    // A literal the model itself uses; a test rules the refusal out.
    #[expect(clippy::unwrap_used, reason = "a literal icon name, covered by a test")]
    alder_view::IconName::new("volume-2").unwrap()
}

/// A token of `app`, in whole pixels.
fn size(tokens: &Tokens, name: &str) -> i32 {
    tokens.app(name).map_or(0, |v| v.round() as i32)
}

fn space(tokens: &Tokens, step: &str) -> i32 {
    tokens.space(step).map_or(0, |v| v.round() as i32)
}

fn card() -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("list");
    card
}

fn row(tokens: &Tokens, class: Option<&str>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
    row.add_css_class("list-row");
    if let Some(class) = class {
        row.add_css_class(class);
    }
    row
}

/// A title over an optional line.
fn words(title: &str, detail: &str) -> gtk::Box {
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_valign(gtk::Align::Center);
    words.set_hexpand(true);
    words.append(&text(title, "row-title"));
    if !detail.is_empty() {
        let detail = text(detail, "hint");
        detail.set_wrap(true);
        words.append(&detail);
    }
    words
}

/// The square behind a row's glyph.
fn tile(tokens: &Tokens, glyph: &str, class: Option<&str>) -> gtk::CenterBox {
    let tile = gtk::CenterBox::new();
    tile.add_css_class("glyph");
    if let Some(class) = class {
        tile.add_css_class(class);
    }
    let side = size(tokens, "settings-glyph");
    tile.set_size_request(side, side);
    tile.set_valign(gtk::Align::Center);
    tile.set_center_widget(Some(&icon(glyph)));
    tile
}

fn device(
    tokens: &Tokens,
    device: &DeviceRow,
    group: &str,
    choose: impl Fn() + 'static,
) -> gtk::Button {
    let button = gtk::Button::builder()
        .accessible_role(gtk::AccessibleRole::Radio)
        .build();
    button.add_css_class("device");
    button.set_widget_name(&focus_name(&format!("{group}-{}", device.id.0)));
    pages::name(&button, &device.label);
    button.update_state(&[gtk::accessible::State::Checked(if device.chosen {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
    let inside = row(tokens, None);
    let radio = gtk::CenterBox::new();
    radio.add_css_class("radio");
    radio.set_valign(gtk::Align::Center);
    if device.chosen {
        radio.add_css_class("on");
        radio.set_center_widget(Some(&pages::check(tokens)));
    }
    inside.append(&radio);
    inside.append(&tile(tokens, device.icon.as_str(), None));
    inside.append(&words(device.title.as_str(), device.detail.as_str()));
    button.set_child(Some(&inside));
    button.connect_clicked(move |_| choose());
    button
}

/// A scale over `min..=max` that reports what the person moves it to.
fn scale(
    tokens: &Tokens,
    range: (f64, f64),
    value: f64,
    syncing: &Rc<Cell<bool>>,
    moved: impl Fn(f64) + 'static,
) -> gtk::Scale {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, range.0, range.1, 1.0);
    scale.set_draw_value(false);
    scale.set_value(value);
    scale.set_size_request(size(tokens, "settings-slider"), -1);
    scale.set_valign(gtk::Align::Center);
    let syncing = Rc::clone(syncing);
    scale.connect_value_changed(move |scale| {
        if !syncing.get() {
            moved(scale.value().round());
        }
    });
    scale
}

/// The percentage after a slider.
fn number(tokens: &Tokens, percent: u8) -> gtk::Label {
    let label = gtk::Label::new(Some(&format!("{percent}%")));
    label.add_css_class("number");
    label.set_xalign(1.0);
    label.set_size_request(size(tokens, "settings-value-width"), -1);
    label
}

/// The room a percentage would take, where a row has none.
fn no_number(tokens: &Tokens) -> gtk::Box {
    let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    space.set_size_request(size(tokens, "settings-value-width"), -1);
    space
}

/// The speaker glyph that mutes.
fn mute(row: &VolumeRow, label: &str, toggle: impl Fn() + 'static) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("mute");
    button.set_valign(gtk::Align::Center);
    button.set_child(Some(&icon(row.icon.as_str())));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button.connect_clicked(move |_| toggle());
    button
}

fn percent_of(value: f64) -> u8 {
    value.clamp(0.0, 100.0) as u8
}

struct Page<'a> {
    tokens: &'a Tokens,
    send: &'a Send,
    live: Live,
}

impl Page<'_> {
    fn sends(&self, event: SoundEvent) -> impl Fn() + 'static {
        let send = Rc::clone(self.send);
        move || send(Event::Sound(event.clone()))
    }

    fn volume_slider(
        &self,
        row: &VolumeRow,
        name: &str,
        moved: impl Fn(u8) -> SoundEvent + 'static,
    ) -> gtk::Scale {
        let send = Rc::clone(self.send);
        let scale = scale(
            self.tokens,
            (0.0, 100.0),
            f64::from(row.percent),
            &self.live.syncing,
            move |value| send(Event::Sound(moved(percent_of(value)))),
        );
        scale.set_widget_name(&focus_name(name));
        scale.update_property(&[gtk::accessible::Property::Label(name)]);
        scale
    }

    fn output(&mut self, view: &Sound) -> gtk::Box {
        let tokens = self.tokens;
        let list = card();
        for d in &view.outputs {
            let choose = self.sends(SoundEvent::ChooseOutput(d.id.clone()));
            list.append(&device(tokens, d, "output", choose));
        }
        if view.outputs.is_empty() && !view.waiting {
            let none = row(tokens, None);
            none.append(&tile(tokens, "unplug", None));
            none.append(&words(
                "No speakers",
                "Plug some in or connect a headset and they appear here.",
            ));
            list.append(&none);
        }
        if let Some(volume) = &view.volume {
            let line = row(tokens, None);
            line.append(&words("Volume", ""));
            let glyph = mute(volume, "Mute", self.sends(SoundEvent::ToggleMute));
            line.append(&glyph);
            let scale = self.volume_slider(volume, "Output volume", SoundEvent::SetVolume);
            line.append(&scale);
            let percent = number(tokens, volume.percent);
            line.append(&percent);
            if let Some(words) = &view.test {
                let test = gtk::Button::with_label(words.as_str());
                test.add_css_class("alder-btn");
                test.set_valign(gtk::Align::Center);
                test.set_widget_name(&focus_name("test"));
                let asked = self.sends(SoundEvent::Test);
                test.connect_clicked(move |_| asked());
                line.append(&test);
            }
            list.append(&line);
            self.live.volume = Some(Slider {
                scale,
                percent,
                glyph: Some(glyph),
            });
        }
        if let Some(tone) = &view.tone {
            let line = row(tokens, Some("tight"));
            line.append(&tile(tokens, "volume-2", Some("busy")));
            line.append(&words(tone.words.as_str(), ""));
            let choice = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "1") / 2);
            choice.add_css_class("segmented");
            choice.set_valign(gtk::Align::Center);
            for (side, label) in [(Side::Left, "Left"), (Side::Right, "Right")] {
                let button = gtk::Button::with_label(label);
                button.set_widget_name(&focus_name(&format!("tone-{label}")));
                if tone.side == side {
                    button.add_css_class("on");
                }
                button.update_state(&[gtk::accessible::State::Pressed(if tone.side == side {
                    gtk::AccessibleTristate::True
                } else {
                    gtk::AccessibleTristate::False
                })]);
                let asked = self.sends(SoundEvent::ToneOn(side));
                button.connect_clicked(move |_| asked());
                choice.append(&button);
            }
            line.append(&choice);
            list.append(&line);
        }
        if let Some(balance) = view.balance {
            let line = row(tokens, None);
            let words = words("Balance", &balance.words());
            line.append(&words);
            let send = Rc::clone(self.send);
            let scale = scale(
                tokens,
                (-100.0, 100.0),
                f64::from(balance.value()),
                &self.live.syncing,
                move |value| send(Event::Sound(SoundEvent::SetBalance(value as i32))),
            );
            scale.add_css_class("balance");
            scale.set_widget_name(&focus_name("balance"));
            scale.update_property(&[gtk::accessible::Property::Label("Balance")]);
            line.append(&scale);
            line.append(&no_number(tokens));
            list.append(&line);
            if let Some(under) = words.last_child().and_downcast::<gtk::Label>() {
                self.live.balance = Some((scale, under));
            }
        }
        list
    }

    fn input(&mut self, view: &Sound) -> gtk::Box {
        let tokens = self.tokens;
        let list = card();
        if view.inputs.is_empty() {
            if !view.waiting {
                let none = row(tokens, None);
                none.append(&tile(tokens, "unplug", None));
                none.append(&words(
                    "No microphone",
                    "Plug one in or connect a headset and it appears here.",
                ));
                list.append(&none);
            }
            return list;
        }
        for d in &view.inputs {
            let choose = self.sends(SoundEvent::ChooseInput(d.id.clone()));
            list.append(&device(tokens, d, "input", choose));
        }
        if let Some(volume) = &view.input_volume {
            let line = row(tokens, Some("tight"));
            line.append(&words("Input volume", ""));
            let scale = self.volume_slider(volume, "Input volume", SoundEvent::SetInputVolume);
            line.append(&scale);
            let percent = number(tokens, volume.percent);
            line.append(&percent);
            list.append(&line);
            self.live.input_volume = Some(Slider {
                scale,
                percent,
                glyph: None,
            });
        }
        if let Some(level) = view.level {
            let line = row(tokens, Some("tight"));
            line.append(&words("Level", ""));
            let bar = gtk::ProgressBar::new();
            bar.add_css_class("level");
            bar.set_valign(gtk::Align::Center);
            bar.set_size_request(size(tokens, "settings-slider"), -1);
            bar.set_fraction(f64::from(level) / 100.0);
            bar.update_property(&[gtk::accessible::Property::Label("Microphone level")]);
            line.append(&bar);
            line.append(&no_number(tokens));
            list.append(&line);
            self.live.level = Some(bar);
        }
        list
    }

    fn app(&mut self, app: &AppRow) -> gtk::Box {
        let tokens = self.tokens;
        let line = row(tokens, Some("tight"));
        let known = gtk::gdk::Display::default()
            .is_some_and(|d| gtk::IconTheme::for_display(&d).has_icon(&app.icon));
        let picture = gtk::Image::from_icon_name(if known {
            &app.icon
        } else {
            "app-window-symbolic"
        });
        picture.set_pixel_size(size(tokens, "app-icon"));
        line.append(&picture);
        let title = text(app.title.as_str(), "row-title");
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_size_request(size(tokens, "settings-name-width"), -1);
        title.set_hexpand(true);
        line.append(&title);
        let name = app.title.as_str();
        let glyph = mute(
            &app.volume,
            &format!("Mute {name}"),
            self.sends(SoundEvent::ToggleAppMute(app.streams.clone())),
        );
        line.append(&glyph);
        let ids = app.streams.clone();
        let scale = self.volume_slider(&app.volume, &format!("{name} volume"), move |percent| {
            SoundEvent::SetAppVolume(ids.clone(), percent)
        });
        line.append(&scale);
        let percent = number(tokens, app.volume.percent);
        line.append(&percent);
        self.live.apps.push(Slider {
            scale,
            percent,
            glyph: Some(glyph),
        });
        line
    }

    fn apps(&mut self, view: &Sound) -> gtk::Box {
        let list = card();
        for app in &view.apps {
            let line = self.app(app);
            list.append(&line);
        }
        if view.apps.is_empty() && !view.waiting {
            let none = row(self.tokens, None);
            none.append(&text("Nothing is playing.", "hint"));
            list.append(&none);
        }
        list
    }
}

/// The page under its header, and the handles that keep it current.
pub fn build(view: &Sound, tokens: &Tokens, send: &Send) -> (gtk::Widget, Live) {
    let mut page = Page {
        tokens,
        send,
        live: Live {
            shape: shape(view),
            syncing: Rc::new(Cell::new(false)),
            volume: None,
            input_volume: None,
            level: None,
            balance: None,
            apps: Vec::new(),
        },
    };
    let column = pages::column(tokens);
    pages::group(&column, "Output", true);
    column.append(&page.output(view));
    pages::group(&column, "Input", false);
    column.append(&page.input(view));
    pages::group(&column, "Apps playing sound", false);
    column.append(&page.apps(view));
    (pages::scrolled(&column, tokens), page.live)
}

impl Live {
    /// Whether these widgets can show `view`; otherwise the page is built again.
    pub fn fits(&self, view: &Sound) -> bool {
        self.shape == shape(view)
    }

    /// The level meter alone: it moves many times a second.
    pub fn show_level(&self, view: &Sound) {
        if let (Some(bar), Some(level)) = (&self.level, view.level) {
            bar.set_fraction(f64::from(level) / 100.0);
        }
    }

    /// Every number, from what the machine said.
    pub fn show(&self, view: &Sound) {
        self.syncing.set(true);
        if let (Some(slider), Some(row)) = (&self.volume, &view.volume) {
            slider.set(row);
        }
        if let (Some(slider), Some(row)) = (&self.input_volume, &view.input_volume) {
            slider.set(row);
        }
        for (slider, app) in self.apps.iter().zip(&view.apps) {
            slider.set(&app.volume);
        }
        if let (Some((scale, words)), Some(balance)) = (&self.balance, view.balance) {
            scale.set_value(f64::from(balance.value()));
            words.set_label(&balance.words());
        }
        self.show_level(view);
        self.syncing.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_settings_model::{Body, fixtures, view};

    fn page(state: &alder_settings_model::State) -> Sound {
        match view(state).unwrap().body {
            Body::Sound(page) => *page,
            _ => panic!("not the Sound page"),
        }
    }

    #[test]
    fn numbers_do_not_change_the_shape_and_devices_do() {
        let first = page(&fixtures::sound());
        let mut louder = first.clone();
        if let Some(volume) = &mut louder.volume {
            volume.percent = 0;
        }
        louder.level = Some(90);
        assert_eq!(shape(&first), shape(&louder));
        assert_ne!(shape(&first), shape(&page(&fixtures::sound_test())));
    }
}
