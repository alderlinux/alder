//! Presentation of the model's headline and machine cards. No sampling here.
use alder_monitor_model::{Headline, MilliCores, OverviewView, VideoMemory};
use alder_ui::widgets;
use alder_view::{IconName, SeriesSlot, ViewError};
use libadwaita::{glib::markup_escape_text, gtk, prelude::*};

pub fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class(class);
    label
}

pub fn column(class: &str) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.add_css_class(class);
    column
}

pub fn line(class: &str) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class(class);
    line
}

pub fn icon(name: &str) -> Result<gtk::Image, ViewError> {
    Ok(widgets::icon(&IconName::new(name)?))
}

pub fn quota(limit: MilliCores) -> String {
    (f64::from(limit.0.get()) / 1000.0).to_string()
}

pub fn count(n: u32, unit: &str) -> String {
    let plural = if n == 1 { "" } else { "s" };
    format!("{n} {unit}{plural}")
}

// Only the supporting line is markup; all names and commands in it are data.
fn headline(view: &Headline) -> (&'static str, String, String) {
    match view {
        Headline::Building {
            grove,
            limit,
            command,
            started,
            processor_free,
            memory_free,
        } => {
            let title = format!(
                "The {} grove is building, using all {} of its cores",
                grove.as_str(),
                quota(*limit)
            );
            let command = markup_escape_text(command.as_str());
            let free = match processor_free {
                Some(cpu) => format!(
                    "Everything else\nhas room: <b>{cpu}</b> of the processor and <b>{memory_free}</b> of memory are free."
                ),
                None => format!("<b>{memory_free}</b> of memory is free."),
            };
            (
                "hammer",
                title,
                format!("<tt>{command}</tt> started {started}. {free}"),
            )
        }
        Headline::Smooth {
            most_memory,
            idle_grove,
        } => {
            let mut body = String::from("Nothing is working hard.");
            if let Some(app) = most_memory {
                let name = markup_escape_text(app.name.as_str());
                let tabs = app
                    .tabs
                    .map(|n| format!(" for {}", count(n, "tab")))
                    .unwrap_or_default();
                body.push_str(&format!(
                    " {name} is using the most memory, <b>{}</b>{tabs}.",
                    app.used
                ));
            }
            if let Some(grove) = idle_grove {
                body.push_str(&format!(
                    " The {} grove is idle.",
                    markup_escape_text(grove.as_str())
                ));
            }
            ("leaf", "Everything’s running smoothly".into(), body)
        }
        Headline::AtLimit { grove, limit } => (
            "gauge",
            format!(
                "The {} grove has reached its limit of {} cores",
                grove.as_str(),
                quota(*limit)
            ),
            String::new(),
        ),
        Headline::Overview => ("gauge", "Overview".into(), String::new()),
    }
}

fn hero(view: &OverviewView) -> Result<gtk::Box, ViewError> {
    let (glyph, title, body) = headline(&view.headline);
    heading(view, glyph, &title, &body)
}

pub fn heading(
    view: &OverviewView,
    glyph: &str,
    title: &str,
    body: &str,
) -> Result<gtk::Box, ViewError> {
    let hero = line("hero");
    let mark = icon(glyph)?;
    mark.set_valign(gtk::Align::Start);
    mark.add_css_class("mark");
    hero.append(&mark);
    let words = column("words");
    words.set_hexpand(true);
    let title = label(title, "headline");
    title.set_wrap(true);
    words.append(&title);
    if !body.is_empty() {
        let caption = label("", "explanation");
        caption.set_markup(body);
        caption.set_wrap(true);
        caption.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        words.append(&caption);
    }
    hero.append(&words);
    let ranges = line("ranges");
    ranges.set_valign(gtk::Align::Start);
    for (i, duration) in view.ranges.iter().enumerate() {
        let button = gtk::ToggleButton::with_label(&duration.to_string());
        button.set_active(i == 0);
        button.set_sensitive(false);
        ranges.append(&button);
    }
    hero.append(&ranges);
    Ok(hero)
}

/// Resolve the display temperature unit from the session's measurement locale.
/// Defaults to Celsius for `C`, `POSIX`, empty, or metric regions.
pub fn region_temperature_unit() -> alder_domain::TemperatureUnit {
    let raw = std::env::var("LC_ALL")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| {
            std::env::var("LC_MEASUREMENT")
                .ok()
                .filter(|v| !v.is_empty())
        })
        .or_else(|| std::env::var("LANG").ok().filter(|v| !v.is_empty()));
    temperature_unit_for_locale(raw.as_deref())
}

fn temperature_unit_for_locale(locale: Option<&str>) -> alder_domain::TemperatureUnit {
    let Some(locale) = locale else {
        return alder_domain::TemperatureUnit::Celsius;
    };
    let base = locale.split(['.', '@']).next().unwrap_or_default();
    let territory = base
        .split_once(['_', '-'])
        .map(|(_, t)| t)
        .unwrap_or_default();
    if matches!(
        territory,
        "US" | "BS" | "BZ" | "KY" | "PW" | "FM" | "MH" | "LR"
    ) {
        alder_domain::TemperatureUnit::Fahrenheit
    } else {
        alder_domain::TemperatureUnit::Celsius
    }
}

pub fn temperature(milli: i32) -> String {
    alder_domain::quantity::temperature(
        alder_domain::Temperature::from_millidegrees_celsius(milli),
        region_temperature_unit(),
    )
    .to_string()
}

pub fn marker(slot: SeriesSlot) -> gtk::Box {
    let dot = line("alder-seg");
    dot.add_css_class(&format!("series-{}", slot.token()));
    dot.set_valign(gtk::Align::Center);
    dot
}

fn trace(chart: &alder_view::Chart) -> gtk::Widget {
    let area = widgets::area(chart);
    // The Overview has compact cards, not the full page chart's height.
    area.set_height_request(-1);
    area.set_vexpand(true);
    area
}

fn legend(
    view: &alder_monitor_model::Breakdown,
    unit: alder_domain::quantity::SizeUnit,
) -> gtk::Widget {
    let legend = column("legend");
    // The kit omits segments smaller than one grid column. Apply positional
    // shades only when all three are drawn, so the keys never shift roles.
    if view
        .meter
        .segments
        .iter()
        .all(|part| part.share.get() >= 10)
    {
        legend.add_css_class("three-parts");
    }
    legend.set_valign(gtk::Align::End);
    legend.set_vexpand(true);
    legend.append(&widgets::segmented_meter(&view.meter));
    let keys = gtk::Grid::new();
    for (name, size, x, y) in [
        ("Apps", view.apps, 0, 0),
        ("Groves", view.groves, 1, 0),
        ("System", view.system, 0, 1),
    ] {
        let item = line("key");
        item.append(&marker(SeriesSlot::Memory));
        item.append(&label(name, "secondary"));
        let value = if size.unit == unit {
            size.amount.to_string()
        } else {
            size.to_string()
        };
        item.append(&label(&value, "strong"));
        keys.attach(&item, x, y, 1, 1);
    }
    legend.append(&keys);
    legend.upcast()
}

fn card(
    slot: SeriesSlot,
    hint: Option<String>,
    value: Option<String>,
    suffix: &str,
    detail: &str,
    chart: Option<gtk::Widget>,
) -> gtk::Box {
    let card = column("metric");
    card.add_css_class("panel");
    card.set_overflow(gtk::Overflow::Hidden);
    card.set_vexpand(false);
    let summary = column("metric-summary");
    let top = line("metric-head");
    top.append(&marker(slot));
    let name = label(&slot.token().to_uppercase(), "eyebrow");
    name.set_hexpand(true);
    top.append(&name);
    if let Some(hint) = hint {
        top.append(&label(&hint, "secondary"));
    }
    summary.append(&top);
    let reading = line("reading");
    reading.append(&label(value.as_deref().unwrap_or("—"), "value"));
    if value.is_some() && !suffix.is_empty() {
        let suffix = label(suffix, "suffix");
        suffix.set_valign(gtk::Align::End);
        reading.append(&suffix);
    }
    summary.append(&reading);
    let detail = label(detail, "secondary");
    detail.set_wrap(true);
    summary.append(&detail);
    card.append(&summary);
    if let Some(chart) = chart {
        card.append(&chart);
    }
    card
}

fn cards(view: &OverviewView) -> gtk::Box {
    let cards = line("metrics");
    cards.set_homogeneous(true);
    let cpu = &view.processor;
    let mut details = count(cpu.cores.get(), "core");
    if let Some(speed) = cpu.speed {
        details.push_str(&format!(" · {:.1} GHz", f64::from(speed.get()) / 1000.0));
    }
    cards.append(&card(
        SeriesSlot::Processor,
        cpu.temperature.map(|v| temperature(v.get())),
        cpu.busy.map(|v| v.to_string()),
        "",
        &details,
        cpu.chart.as_ref().map(trace),
    ));
    let memory = &view.memory;
    cards.append(&card(
        SeriesSlot::Memory,
        Some(memory.total.to_string()),
        memory.in_use.map(|v| v.to_string()),
        "in use",
        &format!("{} free · {} cache", memory.free, memory.cache),
        memory
            .breakdown
            .as_ref()
            .map(|parts| legend(parts, memory.total.unit)),
    ));
    if let Some(gpu) = &view.graphics {
        let mut details = gpu.name.as_str().to_owned();
        match gpu.memory {
            Some(VideoMemory::UsedOf(v)) => details.push_str(&format!(" · {v}")),
            Some(VideoMemory::Used(v)) => details.push_str(&format!(" · {v}")),
            None => {}
        }
        cards.append(&card(
            SeriesSlot::Graphics,
            gpu.temperature.map(|v| temperature(v.get())),
            Some(gpu.busy.to_string()),
            "",
            &details,
            gpu.chart.as_ref().map(trace),
        ));
    }
    if let Some(net) = &view.network {
        let details = [
            net.up.map(|v| format!("{v} up")),
            net.name.as_ref().map(|n| n.as_str().to_owned()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        cards.append(&card(
            SeriesSlot::Network,
            net.connection.as_ref().map(|c| c.as_str().to_owned()),
            net.down.map(|v| v.to_string()),
            "down",
            &details,
            net.chart.as_ref().map(trace),
        ));
    }
    cards
}

/// Keep the viewport, header and actions alive across minute samples.
pub struct Page {
    pub root: gtk::Widget,
    summary: gtk::Box,
    lists: crate::rows::Lists,
}

impl Page {
    pub fn new(view: &OverviewView) -> Result<Self, ViewError> {
        let page = column("overview");
        let summary = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let lists = crate::rows::Lists::new()?;
        page.append(&summary);
        page.append(&lists.grid);
        let root = gtk::ScrolledWindow::builder().child(&page).build().upcast();
        let this = Self {
            root,
            summary,
            lists,
        };
        this.update(view)?;
        Ok(this)
    }

    pub fn update(&self, view: &OverviewView) -> Result<(), ViewError> {
        let hero = hero(view)?;
        while let Some(child) = self.summary.first_child() {
            self.summary.remove(&child);
        }
        self.summary.append(&hero);
        self.summary.append(&cards(view));
        self.lists.update(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_monitor_model::{fixtures, overview};

    #[test]
    fn names_in_the_supporting_line_are_not_markup() {
        let mut view = overview(&fixtures::overview_quiet().unwrap());
        let Headline::Smooth {
            most_memory: Some(app),
            ..
        } = &mut view.headline
        else {
            panic!("missing leader")
        };
        app.name = alder_view::Text::new("A&B <test>");
        let (icon, _, caption) = headline(&view.headline);
        assert_eq!(icon, "leaf");
        assert!(caption.contains("A&amp;B &lt;test&gt;"));
        assert!(caption.contains("<b>4.2 GB</b> for 14 tabs"));
        assert!(caption.ends_with("The rust grove is idle."));
    }
}
