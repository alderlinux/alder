use super::*;
use crate::fixtures;
use alder_apps::{AppEntry, Apps, AppsError, FakeApps, Fixture, Request};
use alder_domain::{AppId, Millis};
use alder_proc::Bytes;
use std::cell::RefCell;
use std::rc::Rc;

fn fake_port() -> FakeApps {
    let entries = vec![
        AppEntry {
            generic_name: Some("Web Browser".into()),
            ..AppEntry::new(AppId::new("com.google.Chrome"), "Chrome")
        },
        AppEntry {
            generic_name: Some("Terminal".into()),
            ..AppEntry::new(AppId::new("dev.alderlinux.Terminal"), "Terminal")
        },
        AppEntry {
            generic_name: Some("File synchronisation".into()),
            ..AppEntry::new(AppId::new("net.syncthing.Syncthing"), "Syncthing")
        },
        AppEntry {
            generic_name: Some("Mail Client".into()),
            ..AppEntry::new(AppId::new("org.mozilla.Thunderbird"), "Thunderbird")
        },
        // Shell & KWin entries must always be excluded.
        AppEntry::new(AppId::new("dev.alderlinux.Taskbar"), "Alder Taskbar"),
        AppEntry::new(AppId::new("org.kde.kwin_wayland"), "KWin"),
    ];
    FakeApps::new(&Fixture {
        entries,
        defaults: Vec::new(),
        terminal: Some(AppId::new("dev.alderlinux.Terminal")),
        startup: vec![
            AppId::new("com.google.Chrome"),
            AppId::new("dev.alderlinux.Terminal"),
            AppId::new("net.syncthing.Syncthing"),
            AppId::new("dev.alderlinux.Taskbar"),
            AppId::new("org.kde.kwin_wayland"),
        ],
    })
}

#[test]
fn excludes_shell_and_kwin_and_toggles_next_sign_in_only() {
    let port = fake_port();
    let mut state = StartupState::default();
    let event = run_command(&port, StartupCommand::Reload);
    state.step(event);

    let view = state.view().unwrap();
    let ids: Vec<_> = view.rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "com.google.Chrome",
            "net.syncthing.Syncthing",
            "dev.alderlinux.Terminal"
        ]
    );
    // Neither shell nor KWin appears.
    assert!(!ids.contains(&"dev.alderlinux.Taskbar"));
    assert!(!ids.contains(&"org.kde.kwin_wayland"));
    // Unobserved entries do not invent an impact rating or sign-in savings (MN2).
    assert!(view.rows.iter().all(|r| r.impact.is_none()));
    assert!(!view.note.as_str().contains("estimated"));
    assert!(view.note.as_str().contains("shell and KWin"));

    // Toggle Chrome off: only SetStartup is ever requested (never launch, stop, or uninstall).
    let chrome = AppId::new("com.google.Chrome");
    let cmds = state.step(StartupEvent::Toggle {
        app: chrome.clone(),
        on: false,
    });
    assert_eq!(
        cmds,
        vec![StartupCommand::SetStartup {
            app: chrome.clone(),
            on: false
        }]
    );
    for cmd in cmds {
        let ev = run_command(&port, cmd);
        state.step(ev);
    }
    assert_eq!(
        port.requests(),
        vec![Request::SetStartup(chrome.clone(), false)]
    );
    let view = state.view().unwrap();
    let row = view.rows.iter().find(|r| r.id == chrome).unwrap();
    assert!(!row.enabled);
    assert_eq!(row.impact, Some(Impact::None));
    assert_eq!(row.description.as_str(), "Not started at sign-in");
    assert_eq!(state.enabled_count(), Some(2));
}

#[test]
fn external_changes_update_displayed_switch_via_watch() {
    let port = fake_port();
    let state = Rc::new(RefCell::new(StartupState::default()));
    let init = run_command(&port, StartupCommand::Reload);
    state.borrow_mut().step(init);

    let watcher_port = port.clone();
    let watcher_state = state.clone();
    let _sub = port.watch(Box::new(move |change| {
        let cmds = watcher_state
            .borrow_mut()
            .step(StartupEvent::ExternalChanged(change.clone()));
        for cmd in cmds {
            let ev = run_command(&watcher_port, cmd);
            watcher_state.borrow_mut().step(ev);
        }
    }));

    // Another tool (e.g. Settings) disables Terminal and enables Thunderbird externally.
    let terminal = AppId::new("dev.alderlinux.Terminal");
    let thunderbird = AppId::new("org.mozilla.Thunderbird");
    port.set_startup(&terminal, false).unwrap();
    port.set_startup(&thunderbird, true).unwrap();

    let view = state.borrow().view().unwrap();
    assert!(!view.rows.iter().find(|r| r.id == terminal).unwrap().enabled);
    assert!(
        view.rows
            .iter()
            .find(|r| r.id == thunderbird)
            .unwrap()
            .enabled
    );
}

#[test]
fn refused_write_rolls_back_switch_and_surfaces_warning_banner() {
    let port = fake_port();
    let mut state = StartupState::default();
    let init = run_command(&port, StartupCommand::Reload);
    state.step(init);

    port.fail_with(AppsError::Refused("read-only autostart directory".into()));
    let chrome = AppId::new("com.google.Chrome");
    let cmds = state.step(StartupEvent::Toggle {
        app: chrome.clone(),
        on: false,
    });
    // Optimistically displayed as off while in flight.
    assert!(
        !state
            .view()
            .unwrap()
            .rows
            .iter()
            .find(|r| r.id == chrome)
            .unwrap()
            .enabled
    );
    for cmd in cmds {
        let ev = run_command(&port, cmd);
        state.step(ev);
    }
    // Refused write rolls the displayed switch back to `true` and shows a warning banner.
    let view = state.view().unwrap();
    assert!(view.rows.iter().find(|r| r.id == chrome).unwrap().enabled);
    assert!(view.error.is_some());
    assert_eq!(port.requests(), Vec::<Request>::new());
}

#[test]
fn unavailable_store_is_distinct_from_disabled_or_empty_list() {
    let port = fake_port();
    port.fail_with(AppsError::Unavailable("cannot read autostart".into()));
    let mut state = StartupState::default();
    let ev = run_command(&port, StartupCommand::Reload);
    state.step(ev);

    let view = state.view().unwrap();
    assert!(view.unavailable.is_some());
    assert!(view.rows.is_empty());
    assert_eq!(state.enabled_count(), None);

    // Recovering with an empty startup list is available (0 enabled), NOT unavailable.
    port.heal();
    for id in [
        "com.google.Chrome",
        "dev.alderlinux.Terminal",
        "net.syncthing.Syncthing",
    ] {
        port.set_startup(&AppId::new(id), false).unwrap();
    }
    let ev = run_command(&port, StartupCommand::Reload);
    state.step(ev);
    let view = state.view().unwrap();
    assert!(view.unavailable.is_none());
    assert_eq!(state.enabled_count(), Some(0));
}

#[test]
fn impact_buckets_warning_ink_and_estimated_sign_in_savings() {
    let state = fixtures::startup_apps_state().unwrap();
    let view = state.view().unwrap();
    assert!(view.unavailable.is_none());
    assert_eq!(view.rows.len(), 4);

    let by_name = |name: &str| view.rows.iter().find(|r| r.name.as_str() == name).unwrap();
    assert_eq!(by_name("Chrome").impact, Some(Impact::High));
    assert!(by_name("Chrome").impact.unwrap().is_warning());
    assert_eq!(by_name("Syncthing").impact, Some(Impact::Medium));
    assert!(!by_name("Syncthing").impact.unwrap().is_warning());
    assert_eq!(by_name("Terminal").impact, Some(Impact::Low));
    assert!(!by_name("Terminal").impact.unwrap().is_warning());
    assert_eq!(by_name("Thunderbird").impact, Some(Impact::None));
    assert!(!by_name("Thunderbird").impact.unwrap().is_warning());
    assert!(!by_name("Thunderbird").enabled);

    // Sign-in savings are explicitly labelled as estimated.
    assert!(view.note.as_str().contains("estimated 9 s"));
    assert!(view.note.as_str().contains("estimated 6 s"));
    assert!(view.note.as_str().contains("Chrome and Syncthing"));

    // Direct classification boundaries.
    assert_eq!(
        Impact::from_observation(FirstMinute {
            cpu: Millis(200),
            peak_memory: Bytes::new(40_000_000),
            sign_in_cost: None,
        }),
        Impact::Low
    );
    assert_eq!(
        Impact::from_observation(FirstMinute {
            cpu: Millis(1_500),
            peak_memory: Bytes::new(100_000_000),
            sign_in_cost: None,
        }),
        Impact::Medium
    );
    assert_eq!(
        Impact::from_observation(FirstMinute {
            cpu: Millis(4_000),
            peak_memory: Bytes::new(600_000_000),
            sign_in_cost: None,
        }),
        Impact::High
    );
}
