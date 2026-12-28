//! Folder tab strip merged into the top window chrome when multiple tabs are open.
use std::rc::Rc;

use alder_files_model::{BrowserView, Event};
use alder_ui::widgets::{self, TabBarCallbacks};
use alder_view::{ActionId, Label, Tab, Text};
use libadwaita::gtk;

pub fn strip(
    view: &BrowserView,
    new_tab: Event,
    send: impl Fn(Event) + 'static,
) -> Result<gtk::Box, String> {
    let send: Rc<dyn Fn(Event)> = Rc::new(send);
    let ids: Rc<Vec<_>> = Rc::new(view.tabs.iter().map(|tab| tab.id).collect());
    let mut tabs = Vec::with_capacity(view.tabs.len());
    for (index, tab) in view.tabs.iter().enumerate() {
        let id = ActionId::new(format!("tab-{index}")).map_err(|e| e.to_string())?;
        let title = Text::new(tab.title.as_str());
        let label =
            Label::new(format!("Tab {}: {}", index + 1, tab.path)).map_err(|e| e.to_string())?;
        let tooltip = Text::new(tab.path.to_string());
        let close_label = Label::new(format!("Close tab {}: {}", index + 1, tab.path))
            .map_err(|e| e.to_string())?;
        tabs.push(Tab {
            id,
            title,
            label,
            tooltip: Some(tooltip),
            lead: tab.lead.clone(),
            current: view.active_tab == tab.id,
            indicator: None,
            close_label: Some(close_label),
        });
    }

    let lookup = |action: &ActionId, ids: &[alder_files_model::TabId]| {
        action
            .as_str()
            .strip_prefix("tab-")
            .and_then(|s| s.parse::<usize>().ok())
            .and_then(|i| ids.get(i).copied())
    };
    let on_select = {
        let send = Rc::clone(&send);
        let ids = Rc::clone(&ids);
        Rc::new(move |action: &ActionId| {
            if let Some(id) = lookup(action, &ids) {
                send(Event::FocusTab(id));
            }
        })
    };
    let on_close = {
        let send = Rc::clone(&send);
        let ids = Rc::clone(&ids);
        Rc::new(move |action: &ActionId| {
            if let Some(id) = lookup(action, &ids) {
                send(Event::CloseTab(id));
            }
        })
    };
    let new_label = Label::new("New tab").map_err(|e| e.to_string())?;
    let on_new = Rc::new(move || send(new_tab.clone()));
    let list_label = Label::new("Folder tabs").map_err(|e| e.to_string())?;
    Ok(widgets::tab_bar(
        &tabs,
        &list_label,
        true,
        TabBarCallbacks {
            on_select,
            on_close,
            on_new: Some((new_label, on_new)),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_files_model::{WindowView, fixtures, step, view};
    use libadwaita::prelude::*;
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
