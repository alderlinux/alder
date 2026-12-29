//! Static loading layout (`14p`) and timed first-reading failure presentation (#1098).
//! Uses only Alder tokens and kit widgets; no spinner, no animation, no fabricated figures.

use alder_monitor_model::loading::{FailureReason, LoadingView, reading_failed_view};
use alder_ui::widgets;
use alder_view::ViewError;
use libadwaita::{gtk, prelude::*};

use crate::overview::{column, icon, label, line};

fn block(class: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("sk");
    b.add_css_class(class);
    b.set_focusable(false);
    b.set_halign(gtk::Align::Start);
    b.set_valign(gtk::Align::Center);
    b
}

fn skeleton_tile() -> gtk::Box {
    let card = column("metric");
    card.add_css_class("panel");
    card.add_css_class("sk-tile");
    card.set_overflow(gtk::Overflow::Hidden);
    card.set_vexpand(false);

    let summary = column("metric-summary");
    let top = line("metric-head");
    top.append(&block("sk-dot"));
    top.append(&block("sk-eyebrow"));
    summary.append(&top);

    let reading = line("reading");
    reading.append(&block("sk-value"));
    summary.append(&reading);
    summary.append(&block("sk-detail"));
    card.append(&summary);

    let chart = column("sk-chart");
    chart.set_vexpand(true);
    card.append(&chart);
    card
}

fn skeleton_row(variant: &str) -> gtk::Box {
    let row = line("sk-row");
    row.append(&block("sk-avatar"));

    let words = column("sk-words");
    words.set_hexpand(true);
    let title = block("sk-title");
    title.add_css_class(variant);
    let sub = block("sk-sub");
    sub.add_css_class(variant);
    words.append(&title);
    words.append(&sub);
    row.append(&words);

    row.append(&block("sk-fig"));
    row.append(&block("sk-fig"));
    row
}

fn section(title: &str, variants: &[&str], class: &str) -> gtk::Box {
    let col = column(class);
    let bar = line("group-title");
    let heading = label(title, "eyebrow");
    heading.set_hexpand(true);
    bar.append(&heading);
    col.append(&bar);

    let panel = column("panel");
    for variant in variants {
        panel.append(&skeleton_row(variant));
    }
    col.append(&panel);
    col
}

/// Static `14p` loading content with `fill-2` placeholder shapes and no movement.
pub fn page(view: &LoadingView) -> Result<gtk::Widget, ViewError> {
    let root = column("overview");

    let hero = line("hero");
    let mark = icon("gauge")?;
    mark.set_valign(gtk::Align::Start);
    mark.add_css_class("mark");
    mark.add_css_class("loading");
    hero.append(&mark);

    let words = column("words");
    words.set_hexpand(true);
    let title = label(view.title.as_str(), "headline");
    title.set_wrap(true);
    words.append(&title);
    let caption = label(view.body.as_str(), "explanation");
    caption.set_wrap(true);
    words.append(&caption);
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
    root.append(&hero);

    let cards = line("metrics");
    cards.set_homogeneous(true);
    for _ in 0..view.tiles {
        cards.append(&skeleton_tile());
    }
    root.append(&cards);

    let grid = gtk::Grid::builder().column_homogeneous(true).build();
    let consumer_variants = ["sk-w2", "sk-w1", "sk-w3", "sk-w0"];
    let grove_variants = ["sk-w0", "sk-w1"];
    grid.attach(
        &section(
            "USING THE MOST",
            &consumer_variants[..view.consumer_rows.min(consumer_variants.len())],
            "consumers",
        ),
        0,
        0,
        3,
        1,
    );
    grid.attach(
        &section(
            "GROVES",
            &grove_variants[..view.grove_rows.min(grove_variants.len())],
            "details",
        ),
        3,
        0,
        2,
        1,
    );
    root.append(&grid);

    Ok(gtk::ScrolledWindow::builder().child(&root).build().upcast())
}

/// Timed or errored first-reading state built on the kit's `empty_state` widget.
pub fn failed(
    reason: FailureReason,
    on_retry: impl Fn() + 'static,
) -> Result<gtk::Widget, ViewError> {
    let view = reading_failed_view(reason)?;
    Ok(widgets::empty_state(&view, move |id| {
        if id.as_str() == "retry" {
            on_retry();
        }
    }))
}
