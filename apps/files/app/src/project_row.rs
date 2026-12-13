//! Project handoffs and Git decorations shared by both presentations.
use alder_domain::Timestamp;
use alder_files_model::project::{Change, Mark, Project};
use alder_ui::widgets;
use alder_view::{ActionId, Tone};
use libadwaita::{gtk, prelude::*};

pub fn row(
    title: &str,
    now: Timestamp,
    project: &Project,
    pick: impl Fn(&ActionId) + 'static,
) -> gtk::Box {
    let checkout = &project.checkout;
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("files-project");
    let icon = gtk::Image::from_icon_name("folder-git-2-symbolic");
    icon.add_css_class("files-project-icon");
    icon.set_valign(gtk::Align::Center);
    row.append(&icon);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let name = gtk::Label::new(Some(title));
    name.add_css_class("files-project-name");
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    top.append(&name);
    let branch = gtk::Label::new(Some(&checkout.branch));
    branch.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    branch.add_css_class("files-branch");
    top.append(&branch);
    if let Some((ahead, behind)) = checkout.ahead_behind {
        for (symbol, count) in [("↑", ahead), ("↓", behind)] {
            if count > 0 {
                let label = gtk::Label::new(Some(&format!("{symbol}{count}")));
                label.add_css_class("files-note");
                top.append(&label);
            }
        }
    }
    words.append(&top);
    let detail = checkout.detail(now);
    if !detail.is_empty() {
        let summary = gtk::Label::new(Some(&detail));
        summary.set_xalign(0.0);
        summary.set_ellipsize(gtk::pango::EllipsizeMode::End);
        summary.add_css_class("files-sort");
        words.append(&summary);
    }
    row.append(&words);
    let actions = widgets::open_in_bar(&project.open_in, pick);
    actions.set_valign(gtk::Align::Center);
    row.append(&actions);
    row
}

pub fn dim(widget: &impl IsA<gtk::Widget>, mark: Option<Mark>) {
    if mark == Some(Mark::File(Change::Ignored)) {
        widget.add_css_class("files-ignored");
    }
}

pub fn badge(mark: Option<Mark>) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_valign(gtk::Align::Center);
    label.set_halign(gtk::Align::Center);
    if let Some(mark) = mark
        && let Some((text, tone)) = mark.badge()
    {
        label.set_label(text);
        label.set_tooltip_text(Some(&mark.description()));
        label.update_property(&[gtk::accessible::Property::Label(&mark.description())]);
        label.add_css_class("files-badge");
        label.add_css_class(match tone {
            Tone::Warn if matches!(mark, Mark::Inside(_)) => "inside",
            Tone::Warn => "modified",
            Tone::Ok => "added",
            Tone::Info => "untracked",
            Tone::Danger => "problem",
            Tone::Neutral | Tone::Accent => "neutral",
        });
    }
    label
}
