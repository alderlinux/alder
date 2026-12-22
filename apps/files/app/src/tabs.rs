//! Header strip for the focused browser, below the kit path bar as in 15b.
use std::rc::Rc;

use alder_files_model::{BrowserView, Event};
use alder_ui::widgets;
use alder_view::{IconName, Lead};
use libadwaita::{glib, gtk, prelude::*};

fn button(icon: &str, label: &str) -> Result<gtk::Button, String> {
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("alder-tool");
    button.set_valign(gtk::Align::Center);
    button.set_child(Some(&widgets::icon(
        &IconName::new(icon).map_err(|e| e.to_string())?,
    )));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button.set_tooltip_text(Some(label));
    Ok(button)
}

pub fn strip(
    view: &BrowserView,
    new_tab: Event,
    send: impl Fn(Event) + 'static,
) -> Result<gtk::Box, String> {
    let send = Rc::new(send);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("files-tabs");
    let tabs = gtk::Box::builder()
        .homogeneous(true)
        .accessible_role(gtk::AccessibleRole::TabList)
        .build();
    tabs.update_property(&[gtk::accessible::Property::Label("Folder tabs")]);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&tabs)
        .hexpand(true)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .build();
    row.append(&scroll);
    for (index, tab) in view.tabs.iter().enumerate() {
        let id = tab.id;
        let active = view.active_tab == id;
        let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        group.add_css_class("files-tab");
        if active {
            group.add_css_class("current");
            let adjustment = scroll.hadjustment();
            group.add_tick_callback(move |group, _| {
                let Some(bounds) = group.parent().and_then(|p| group.compute_bounds(&p)) else {
                    return glib::ControlFlow::Break;
                };
                if bounds.width() == 0.0 {
                    return glib::ControlFlow::Continue;
                }
                adjustment.clamp_page(
                    f64::from(bounds.x()),
                    f64::from(bounds.x() + bounds.width()),
                );
                glib::ControlFlow::Break
            });
        }
        if !active
            && index
                .checked_sub(1)
                .and_then(|i| view.tabs.get(i))
                .is_some_and(|prev| prev.id != view.active_tab)
        {
            let divider = gtk::Separator::new(gtk::Orientation::Vertical);
            divider.add_css_class("files-tab-divider");
            group.append(&divider);
        }
        let focus = gtk::Button::builder()
            .has_frame(false)
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Tab)
            .build();
        focus.add_css_class("files-tab-focus");
        let label = format!("Tab {}: {}", index + 1, tab.path);
        focus.update_property(&[gtk::accessible::Property::Label(&label)]);
        focus.update_state(&[gtk::accessible::State::Selected(Some(active))]);
        focus.set_tooltip_text(Some(&tab.path.to_string()));
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        content.set_halign(gtk::Align::Center);
        match &tab.lead {
            Lead::Icon(icon) => content.append(&widgets::icon(icon)),
            Lead::App(app) => content.append(&widgets::app_icon(app)),
            Lead::Grove(letter, dye) => content.append(&widgets::monogram(
                *letter,
                *dye,
                widgets::MonogramSize::Chip,
            )),
            Lead::None => (),
        }
        let title = gtk::Label::new(Some(tab.title.as_str()));
        title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        title.set_single_line_mode(true);
        title.add_css_class("files-tab-title");
        content.append(&title);
        focus.set_child(Some(&content));
        let select = send.clone();
        focus.connect_clicked(move |_| select(Event::FocusTab(id)));
        group.append(&focus);
        let close = button("x", &format!("Close tab {}: {}", index + 1, tab.path))?;
        let dismiss = send.clone();
        close.connect_clicked(move |_| dismiss(Event::CloseTab(id)));
        group.append(&close);
        tabs.append(&group);
    }
    let add = button("plus", "New tab")?;
    add.connect_clicked(move |_| send(new_tab.clone()));
    row.append(&add);
    Ok(row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_files_model::{WindowView, fixtures, step, view};
    use std::cell::RefCell;

    #[test]
    #[ignore = "requires a disposable GTK display with GTK_A11Y=test"]
    fn duplicate_paths_have_named_focus_and_close_buttons_with_distinct_targets()
    -> Result<(), Box<dyn std::error::Error>> {
        gtk::init()?;
        let (state, _) = fixtures::home()?;
        let first = state.active_tab();
        let open = Event::NewTab(state.current().ok_or("missing Home")?.clone());
        let state = step(state, open.clone()).0;
        let second = state.active_tab();
        let WindowView::Browser(view) = view(&state)? else {
            return Err("no browser".into());
        };
        let sent = Rc::new(RefCell::new(Vec::new()));
        let log = sent.clone();
        let row = strip(&view, open.clone(), move |event| {
            log.borrow_mut().push(event)
        })?;
        let tabs = row
            .first_child()
            .and_downcast::<gtk::ScrolledWindow>()
            .and_then(|scroll| scroll.child())
            .and_then(|viewport| viewport.first_child())
            .ok_or("missing tabs")?;
        assert_eq!(tabs.accessible_role(), gtk::AccessibleRole::TabList);
        let groups = std::iter::successors(tabs.first_child(), |w| w.next_sibling());
        let mut labels = Vec::new();
        for group in groups {
            let focus = group
                .first_child()
                .and_downcast::<gtk::Button>()
                .ok_or("no tab")?;
            assert_eq!(focus.accessible_role(), gtk::AccessibleRole::Tab);
            assert!(gtk::test_accessible_has_state(
                &focus,
                gtk::AccessibleState::Selected
            ));
            let close = group
                .last_child()
                .and_downcast::<gtk::Button>()
                .ok_or("no close")?;
            labels.push(close.tooltip_text().ok_or("missing close name")?);
            for button in [focus, close] {
                assert!(gtk::test_accessible_has_property(
                    &button,
                    gtk::AccessibleProperty::Label
                ));
                button.emit_clicked();
            }
        }
        assert_ne!(labels.first(), labels.last());
        let plus = row
            .last_child()
            .and_downcast::<gtk::Button>()
            .ok_or("no plus")?;
        assert!(gtk::test_accessible_has_property(
            &plus,
            gtk::AccessibleProperty::Label
        ));
        plus.emit_clicked();
        assert_eq!(
            sent.take(),
            [
                Event::FocusTab(first),
                Event::CloseTab(first),
                Event::FocusTab(second),
                Event::CloseTab(second),
                open
            ]
        );
        Ok(())
    }
}
