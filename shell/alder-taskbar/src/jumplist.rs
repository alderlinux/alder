//! The right-click menu of a taskbar icon (#687): the app's jump list as `alder-shell-model`
//! decides it, with the pin toggle last. Edge code: it reads the app's actions through
//! `alder-apps`, its recent files through `alder-fileops`, and starts things through the
//! `Launcher` port.

use alder_apps::open::{
    EntryKind, Launch, Launcher, Offer, OpenLabel, OpenProvider, PathTarget, Snapshot, Step,
    Target, entry_id, plan, run as run_steps,
};
use alder_apps::{Apps, Origin};
use alder_apps_gio::{Dirs, GioApps, GioLauncher};
use alder_command::Provider;
use alder_fileops::Recents;
use alder_fileops_gio::GioRecents;
use alder_shell_model::jump::{
    ActionInfo, GroveRow, OfferInfo, RecentFile, Row, Subject, jump_list,
};
use alder_shell_model::{AppId, TaskbarItem};
use groves_client::GroveClient;
use groves_core::location::Roots;
use groves_core::port::{GroveInfo, GroveState};
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::{Shared, pinning};

/// How many recents to read: enough that the ones of this app survive the filter.
const READ: usize = 60;
/// Groves' own icon: its menu lists the groves.
const GROVES_APP: &str = "dev.alderlinux.Groves";

/// How long a worker waits for Groves: slow is no offers.
const ASK_TIMEOUT_MS: i32 = 500;
/// How long a cold Groves is given to come up.
const COLD_START_SECS: u64 = 6;

/// What the right-click needs from the disk and from Groves. Read on a worker.
struct Gathered {
    actions: Vec<ActionInfo>,
    recents: Vec<RecentFile>,
    offers: Vec<Offer>,
    /// For Groves' own icon: each grove and the offer that opens a terminal in it.
    groves: Vec<(GroveRow, Offer)>,
    snapshot: Snapshot,
    infos: Vec<GroveInfo>,
}

fn roots(home: &std::path::Path) -> Roots {
    Roots {
        home: home.to_path_buf(),
        groves: home.join("Groves"),
    }
}

/// Every grove, asked of Groves, which the bus starts when it is not running. `None` when it does
/// not answer: the menu then has no grove rows.
fn list_groves(home: &std::path::Path) -> Option<Vec<GroveInfo>> {
    let client = match GroveClient::connect(roots(home)) {
        Ok(c) => c,
        Err(e) => {
            tracing::info!("jump list: Groves is not reachable: {e}");
            return None;
        }
    };
    // A grove app is a reason to want Groves: the bus starts it when it is not running, and the
    // question is asked again for a few seconds while it comes up (found in the VM: asked
    // without autostart, a cold Groves never answered, so the menu had no Open in rows). This
    // runs on a worker, so the wait is the menu appearing a moment late, never a frozen bar.
    let client = client
        .with_timeout(ASK_TIMEOUT_MS)
        .with_autostart(std::time::Duration::from_secs(COLD_START_SECS));
    match groves_core::port::Groves::list(&client) {
        Ok(i) => Some(i),
        Err(e) => {
            tracing::info!("jump list: Groves did not answer: {e:?}");
            None
        }
    }
}

/// What the state says in the menu.
fn state_word(state: &GroveState) -> &'static str {
    match state {
        GroveState::Running => "Running",
        GroveState::Stopped => "Stopped",
        GroveState::Updating => "Updating",
        GroveState::Creating => "Creating",
        GroveState::Error => "Needs attention",
        GroveState::ImageMissing => "Image missing",
        GroveState::Deleting => "Deleting",
        GroveState::Other(_) => "",
    }
}

/// The rows of Groves' own icon: each grove, and the plan that opens a terminal in it. A grove that
/// cannot take a terminal now (being made or deleted) is listed by its state but has no offer, so
/// it has no row: the menu says what a click can do.
fn grove_rows(infos: &[GroveInfo], snapshot: &Snapshot) -> Vec<(GroveRow, Offer)> {
    infos
        .iter()
        .filter_map(|info| {
            let target = Target::Grove(info.name.clone());
            let offer = OpenProvider::new(&target, snapshot, infos)
                .offers()
                .iter()
                .find(|o| {
                    o.label == OpenLabel::Terminal
                        && matches!(&o.place, alder_apps::door::Place::Grove(g) if g == &info.name)
                })
                .cloned()?;
            Some((
                GroveRow {
                    name: info.name.to_string(),
                    state: state_word(&info.state).to_owned(),
                    monogram: info.monogram,
                },
                offer,
            ))
        })
        .collect()
}

/// The offers about the grove `app` came from, if it came from one and Groves answers.
fn grove_offers(
    origin: &Origin,
    snapshot: &Snapshot,
    home: &std::path::Path,
) -> (Vec<Offer>, Vec<GroveInfo>) {
    let Origin::Grove(name) = origin else {
        tracing::debug!("jump list: not a grove app ({origin:?})");
        return (Vec::new(), Vec::new());
    };
    let Some(infos) = list_groves(home) else {
        return (Vec::new(), Vec::new());
    };
    let Some(info) = infos
        .iter()
        .find(|i| i.name.to_string() == name.to_string())
    else {
        return (Vec::new(), infos);
    };
    let target = Target::Path(PathTarget::new(
        info.home.clone(),
        EntryKind::Folder,
        &roots(home),
    ));
    let provider = OpenProvider::new(&target, snapshot, &infos);
    let offers = provider
        .candidates()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|c| provider.run(&c.entry.id).cloned())
        .filter(|o| matches!(o.place, alder_apps::door::Place::Grove(_)))
        .collect();
    (offers, infos)
}

fn gather(app: &AppId, home: &std::path::Path) -> Gathered {
    let entry = GioApps::new(Dirs::from_environment())
        .list()
        .unwrap_or_default()
        .into_iter()
        .find(|e| &e.id == app);
    let actions = entry
        .iter()
        .flat_map(|e| e.actions.iter())
        .map(|a| ActionInfo {
            id: a.id.clone(),
            name: a.name.clone(),
        })
        .collect();
    let recents = GioRecents::new()
        .list(READ)
        .unwrap_or_default()
        .into_iter()
        .filter(|r| &r.app == app)
        .map(|r| RecentFile {
            path: r.path.to_string(),
            opened: r.opened.millis(),
            present: r.present,
        })
        .collect();
    let snapshot = Snapshot::read(&GioApps::new(Dirs::from_environment()), &[]).unwrap_or_default();
    let (offers, mut infos) = entry
        .as_ref()
        .map(|e| grove_offers(&e.origin, &snapshot, home))
        .unwrap_or_default();
    let mut groves = Vec::new();
    if *app == AppId::new(GROVES_APP)
        && let Some(all) = list_groves(home)
    {
        groves = grove_rows(&all, &snapshot);
        infos = all;
    }
    Gathered {
        actions,
        recents,
        offers,
        groves,
        snapshot,
        infos,
    }
}

fn subject(shared: &Shared, item: &TaskbarItem, g: &Gathered) -> Subject {
    Subject {
        app: item.app.clone(),
        actions: g.actions.clone(),
        offers: g
            .offers
            .iter()
            .map(|o| OfferInfo {
                id: entry_id(o),
                label: o.label.text().to_owned(),
                detail: o.detail.text(),
            })
            .collect(),
        recents: g.recents.clone(),
        groves: g.groves.iter().map(|(row, _)| row.clone()).collect(),
        running: !item.windows.is_empty(),
        pinned: pinning::is_pinned(shared, &item.app),
    }
}

/// Carries out an offer: the plan checks the grove again, a stopped grove is started on a worker,
/// then the launcher port starts the app.
fn hand_off(offer: Offer, g: &Gathered) {
    let steps = match plan(&offer, &g.snapshot, &g.infos) {
        Ok(steps) => steps,
        Err(e) => return tracing::warn!("jump list: {e}"),
    };
    let (starts, rest): (Vec<Step>, Vec<Step>) = steps
        .into_iter()
        .partition(|s| matches!(s, Step::StartGrove(_)));
    alder_ui::tasks::spawn_local(async move {
        let home = glib::home_dir();
        let h = home.clone();
        let done = alder_ui::tasks::spawn_blocking(move || {
            let client = GroveClient::connect(roots(&h)).map_err(|e| e.to_string())?;
            if !starts.is_empty() {
                run_steps(&starts, &client, &alder_apps::open::FakeLauncher::default())
                    .map_err(|e| e.to_string())?;
            }
            Ok::<_, String>(client)
        })
        .await;
        let client = match done {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => return tracing::warn!("jump list: {e}"),
            Err(_) => return tracing::warn!("jump list: the worker stopped"),
        };
        let launcher = GioLauncher::new(alder_ui::activation_token);
        if let Err(e) = run_steps(&rest, &client, &launcher) {
            tracing::warn!("jump list: {e}");
        }
    });
}

fn run(launch: &Launch) {
    let launcher = GioLauncher::new(alder_ui::activation_token);
    if let Err(e) = launcher.launch(launch) {
        tracing::warn!("jump list: {e}");
    }
}

/// Shows the menu of `item` over `button`.
pub fn menu(shared: &Shared, item: &TaskbarItem, button: &gtk::Button) {
    let (shared, item, button) = (shared.clone(), item.clone(), button.clone());
    alder_ui::tasks::spawn_local(async move {
        let app = item.app.clone();
        let home = glib::home_dir();
        let gathered = alder_ui::tasks::spawn_blocking(move || gather(&app, &home)).await;
        match gathered {
            Ok(g) => show(&shared, &item, &button, g),
            Err(_) => tracing::warn!("jump list: the worker stopped"),
        }
    });
}

fn show(shared: &Shared, item: &TaskbarItem, button: &gtk::Button, g: Gathered) {
    let g = std::rc::Rc::new(g);
    let subject = subject(shared, item, &g);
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
            Row::Grove(_) => 0,
            Row::NewWindow | Row::Action(_) => 1,
            Row::Offer(_) => 2,
            Row::Recent(_) => 3,
            Row::Pin | Row::Unpin => 4,
        };
        if matches!(row, Row::Grove(_)) && last.is_none() {
            let head = gtk::Label::new(Some("Open a terminal in"));
            head.add_css_class("task-menu-head");
            head.set_xalign(0.0);
            list.append(&head);
        }
        if last.is_some_and(|l| l != group) {
            list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        last = Some(group);
        let label = match &row {
            Row::Grove(g) => format!("{}    {}", g.name, g.state),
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
        let (s, app, pop, g) = (shared.clone(), item.app.clone(), popover.clone(), g.clone());
        b.connect_clicked(move |b| match &row {
            Row::Grove(row) => {
                pop.popdown();
                if let Some((_, offer)) = g.groves.iter().find(|(r, _)| r.name == row.name) {
                    hand_off(offer.clone(), &g);
                }
            }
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
            Row::Offer(o) => {
                pop.popdown();
                if let Some(offer) = g.offers.iter().find(|x| entry_id(x) == o.id) {
                    hand_off(offer.clone(), &g);
                }
            }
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
