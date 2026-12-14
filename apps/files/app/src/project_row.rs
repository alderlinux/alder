//! Project handoffs and Git decorations shared by both presentations.
use alder_domain::Timestamp;
use alder_files_model::project::{Change, Mark, Project};
use alder_ui::widgets;
use alder_view::{ActionId, Tone};
use libadwaita::{gtk, prelude::*};

#[expect(
    deprecated,
    reason = "Squeezer fits labels by their GTK requisitions, without a fixed breakpoint"
)]
fn fit(full: &gtk::Label, short: &gtk::Label) -> gtk::Widget {
    let label = libadwaita::Squeezer::new();
    label.add(full);
    label.add(short);
    label.upcast()
}

pub fn row(
    title: &str,
    now: Timestamp,
    project: &Project,
    pick: impl Fn(&ActionId) + 'static,
) -> libadwaita::WrapBox {
    let checkout = &project.checkout;
    let summary = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    summary.set_hexpand(true);
    summary.set_valign(gtk::Align::Center);
    let icon = gtk::Image::from_icon_name("folder-git-2-symbolic");
    icon.add_css_class("files-project-icon");
    icon.set_valign(gtk::Align::Center);
    summary.append(&icon);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let name = gtk::Label::new(Some(title));
    name.set_tooltip_text(Some(title));
    name.add_css_class("files-project-name");
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    top.append(&name);
    let branch = gtk::Label::new(Some(&checkout.branch));
    branch.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    branch.set_tooltip_text(Some(&checkout.branch));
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
        // Reserve the counts and age before offering extra space to the verbs.
        let line = gtk::Label::new(Some(&detail));
        line.set_xalign(0.0);
        line.add_css_class("files-sort");
        words.append(&line);
    }
    summary.append(&words);
    let actions = widgets::project_open_in_bar(&project.open_in, pick, fit);
    let row = libadwaita::WrapBox::builder()
        .wrap_policy(libadwaita::WrapPolicy::Minimum)
        .align(1.0)
        .child_spacing(actions.spacing())
        .line_spacing(actions.spacing())
        .build();
    row.add_css_class("files-project");
    row.append(&summary);
    if !project.open_in.items.is_empty() {
        actions.set_valign(gtk::Align::Center);
        row.append(&actions);
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use alder_files_model::{WindowView, fixtures, view};
    use std::{cell::RefCell, rc::Rc};

    #[test]
    #[ignore = "requires a disposable GTK display with GTK_A11Y=test"]
    fn project_actions_shorten_wrap_and_keep_focus_and_targets()
    -> Result<(), Box<dyn std::error::Error>> {
        use gtk::Orientation::{Horizontal, Vertical};
        libadwaita::init()?;
        assert!(alder_ui::install_app_stylesheet(alder_ui::AppScheme::Light));
        let window = gtk::Window::new();
        window.add_css_class("files");
        crate::style::Style::load()?.install(&gtk::prelude::WidgetExt::display(&window));
        let (state, _) = fixtures::project()?;
        let WindowView::Browser(view) = view(&state)? else {
            return Err("missing browser".into());
        };
        let mut project = view.project.ok_or("missing project")?;
        let targets: Vec<_> = project
            .open_in
            .items
            .iter()
            .map(|item| item.id.clone())
            .collect();
        assert_eq!(targets.len(), 2);
        let picked = Rc::new(RefCell::new(Vec::new()));
        let log = picked.clone();
        let strip = row(view.title.as_str(), view.now, &project, move |id| {
            log.borrow_mut().push(id.clone())
        });
        window.set_child(Some(&strip));
        window.present();
        let summary = strip.first_child().ok_or("missing summary")?;
        let actions = strip.last_child().ok_or("missing actions")?;
        let terminal = actions
            .first_child()
            .and_downcast::<gtk::Button>()
            .ok_or("missing Terminal")?;
        let code = terminal
            .next_sibling()
            .and_downcast::<gtk::Button>()
            .ok_or("missing VS Code")?;
        assert!(code.next_sibling().is_none());
        assert!(terminal.grab_focus());
        let (narrow, wide, ..) = strip.measure(Horizontal, -1);
        let (short, full, ..) = actions.measure(Horizontal, -1);
        assert!(short < full);
        let compact = wide - (full - short) / 2;
        let names = ["Open in Terminal", "Open in VS Code"];
        for width in [wide, compact, narrow, wide] {
            let height = strip.measure(Vertical, width).0;
            strip.allocate(width, height, -1, None);
            assert!(terminal.is_focus());
            let text = summary.compute_bounds(&strip).ok_or("summary bounds")?;
            let buttons = actions.compute_bounds(&strip).ok_or("action bounds")?;
            assert_eq!(buttons.y() >= text.y() + text.height(), width == narrow);
            assert!(
                strip
                    .compute_bounds(&strip)
                    .ok_or("row bounds")?
                    .contains_rect(&buttons)
            );
            let expected = if width == compact || (width == narrow && actions.width() < full) {
                ["Terminal", "VS Code"]
            } else {
                names
            };
            for ((button, name), caption) in [(&terminal, names[0]), (&code, names[1])]
                .into_iter()
                .zip(expected)
            {
                let visible = button
                    .child()
                    .ok_or("missing label")?
                    .property::<gtk::Widget>("visible-child");
                let label = visible
                    .downcast_ref::<gtk::Label>()
                    .ok_or("visible label")?;
                assert_eq!(label.text(), caption);
                assert!(button.is_sensitive());
                assert_eq!(button.tooltip_text().as_deref(), Some(name));
                assert!(gtk::test_accessible_has_property(
                    button,
                    gtk::AccessibleProperty::Label
                ));
                button.emit_clicked();
            }
            assert_eq!(picked.take(), targets);
        }

        // Stress only the presentation; these readiness states aren't host offers.
        project.checkout.branch = "feature/review-".repeat(20);
        project.open_in.items[0].readiness = alder_view::Readiness::StartsGroveFirst;
        project.open_in.items[1].readiness = alder_view::Readiness::Unavailable;
        let long = row(&"long name ".repeat(20), view.now, &project, |_| {});
        window.set_child(Some(&long));
        let width = long.measure(Horizontal, -1).0;
        long.allocate(width, long.measure(Vertical, width).0, -1, None);
        let actions = long.last_child().ok_or("missing actions")?;
        assert!(
            long.compute_bounds(&long)
                .ok_or("row bounds")?
                .contains_rect(&actions.compute_bounds(&long).ok_or("actions")?)
        );
        let note = actions
            .first_child()
            .and_downcast::<gtk::Button>()
            .and_then(|button| button.child())
            .and_then(|lines| lines.last_child())
            .and_downcast::<gtk::Label>()
            .ok_or("missing start explanation")?;
        assert_eq!(note.text(), "stopped, starts it first");
        assert!(note.is_mapped());
        assert!(
            !actions
                .last_child()
                .ok_or("missing VS Code")?
                .is_sensitive()
        );
        window.close();
        Ok(())
    }
}
