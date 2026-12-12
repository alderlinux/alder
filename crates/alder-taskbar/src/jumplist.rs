//! The right-click menu of a taskbar icon (#687): the app's jump list as `alder-shell-model`
//! decides it, with the pin toggle last. Edge code: it reads the app's actions through
//! `alder-apps`, its recent files through `alder-fileops`, and starts things through the
//! `Launcher` port.

use alder_apps::Apps;
use alder_apps::open::{Launch, Launcher};
use alder_apps_gio::{Dirs, GioApps, GioLauncher};
use alder_fileops::Recents;
use alder_fileops_gio::GioRecents;
use alder_shell_model::TaskbarItem;
use alder_shell_model::jump::{ActionInfo, RecentFile, Row, Subject, jump_list};
use gtk::prelude::*;
use gtk4 as gtk;

use crate::{Shared, pinning};

/// How many recents to read: enough that the ones of this app survive the filter.
const READ: usize = 60;

fn subject(shared: &Shared, item: &TaskbarItem) -> Subject {
    let actions = GioApps::new(Dirs::from_environment())
        .list()
        .unwrap_or_default()
        .into_iter()
        .find(|e| e.id == item.app)
        .map(|e| {
            e.actions
                .into_iter()
                .map(|a| ActionInfo {
                    id: a.id,
                    name: a.name,
                })
                .collect()
        })
        .unwrap_or_default();
    let recents = GioRecents::new()
        .list(READ)
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.app == item.app)
        .map(|r| RecentFile {
            path: r.path.to_string(),
            opened: r.opened.millis(),
            present: r.present,
        })
        .collect();
    Subject {
        app: item.app.clone(),
        actions,
        offers: Vec::new(),
        recents,
        running: !item.windows.is_empty(),
        pinned: pinning::is_pinned(shared, &item.app),
    }
}

fn run(launch: &Launch) {
    let launcher = GioLauncher::new(alder_ui::activation_token);
    if let Err(e) = launcher.launch(launch) {
        tracing::warn!("jump list: {e}");
    }
}

/// Shows the menu of `item` over `button`.
pub fn menu(shared: &Shared, item: &TaskbarItem, button: &gtk::Button) {
    let subject = subject(shared, item);
    let fixed = pinning::fixed(shared);
    let rows: Vec<Row> = jump_list(&subject)
        .into_iter()
        .filter(|r| !(fixed && matches!(r, Row::Pin | Row::Unpin)))
        .collect();
    if rows.is_empty() {
        return;
    }
    let popover = gtk::Popover::new();
    popover.set_parent(button);
    popover.add_css_class("task-menu");
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let mut last: Option<u8> = None;
    for row in rows {
        let group = match row {
            Row::NewWindow | Row::Action(_) => 0,
            Row::Offer(_) => 1,
            Row::Recent(_) => 2,
            Row::Pin | Row::Unpin => 3,
        };
        if last.is_some_and(|l| l != group) {
            list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        last = Some(group);
        let label = match &row {
            Row::NewWindow => "New window".to_owned(),
            Row::Action(a) => a.name.clone(),
            Row::Offer(o) => o.label.clone(),
            Row::Recent(p) => std::path::Path::new(p)
                .file_name()
                .map_or_else(|| p.clone(), |n| n.to_string_lossy().into_owned()),
            Row::Pin => "Pin to taskbar".to_owned(),
            Row::Unpin => "Unpin from taskbar".to_owned(),
        };
        let b = gtk::Button::with_label(&label);
        b.add_css_class("flat");
        if let Some(child) = b.child().and_downcast::<gtk::Label>() {
            child.set_xalign(0.0);
        }
        if let Row::Recent(p) = &row {
            b.set_tooltip_text(Some(p));
        }
        let (s, app, pop) = (shared.clone(), item.app.clone(), popover.clone());
        b.connect_clicked(move |b| match &row {
            Row::NewWindow => {
                pop.popdown();
                run(&Launch::Activate(app.clone()));
            }
            Row::Action(a) => {
                pop.popdown();
                run(&Launch::Action {
                    app: app.clone(),
                    action: a.id.clone(),
                });
            }
            Row::Offer(_) => pop.popdown(),
            Row::Recent(p) => {
                pop.popdown();
                run(&Launch::OpenWith {
                    app: app.clone(),
                    paths: vec![p.into()],
                });
            }
            Row::Pin => pinning::toggle(&s, &app, false, b, &pop),
            Row::Unpin => pinning::toggle(&s, &app, true, b, &pop),
        });
        list.append(&b);
    }
    popover.set_child(Some(&list));
    popover.connect_closed(|p| {
        let p = p.clone();
        gtk::glib::idle_add_local_once(move || p.unparent());
    });
    popover.popup();
}
