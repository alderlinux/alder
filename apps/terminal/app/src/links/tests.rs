use super::*;
use alder_apps::open::FakeLauncher;
use std::cell::Cell;

fn browser_catalog() -> Catalog {
    Rc::new(|| Some(alder_terminal_model::fixtures::browser_apps()))
}

fn empty_catalog() -> Catalog {
    Rc::new(|| Some(Snapshot::default()))
}

#[test]
fn pointer_confirmation_launches_verified_browser_url_and_never_uses_display_text() {
    let launcher = FakeLauncher::new();
    let sink = launcher.clone();
    // Spoofed OSC 8 link: displayed text might say "https://trusted.example",
    // while the real OSC 8 target is "https://evil.example/phish".
    let link = links::recognise_osc8("https://evil.example/phish").unwrap();
    assert!(link.display_text_differs(Some("https://trusted.example")));
    assert_eq!(link.display_destination(), "https://evil.example/phish");
    assert_eq!(
        link.accessible_label(),
        "Open https://evil.example/phish in Browser"
    );

    let apps = alder_terminal_model::fixtures::browser_apps();
    let offer = link.offer(&apps).unwrap();
    let shown = Shown {
        offer,
        link: link.clone(),
    };

    let context = glib::MainContext::new();
    context
        .with_thread_default(|| {
            let mut pointer = Pointer::default();
            let target = link.clone();
            pointer.confirm(
                shown,
                std::future::ready(Some(apps)),
                move || Some(target),
                Rc::new(move |handoff| assert!(handoff.deliver(&sink))),
            );
            while context.iteration(false) {}
        })
        .unwrap();

    assert_eq!(launcher.launched(), [Launch::OpenUrl(link.url().clone())]);
}

#[test]
fn pointer_confirmation_fails_closed_when_target_changes_or_disappears() {
    let launcher = FakeLauncher::new();
    let link = links::recognise_osc8("https://original.example/page").unwrap();
    let swapped = links::recognise_osc8("https://swapped.example/page").unwrap();
    let apps = alder_terminal_model::fixtures::browser_apps();
    let offer = link.offer(&apps).unwrap();

    let context = glib::MainContext::new();
    context
        .with_thread_default(|| {
            for rechecked in [Some(swapped.clone()), None] {
                let sink = launcher.clone();
                let mut pointer = Pointer::default();
                let called = Rc::new(Cell::new(false));
                let flag = called.clone();
                pointer.confirm(
                    Shown {
                        offer: offer.clone(),
                        link: link.clone(),
                    },
                    std::future::ready(Some(apps.clone())),
                    move || {
                        flag.set(true);
                        rechecked
                    },
                    Rc::new(move |handoff| assert!(handoff.deliver(&sink))),
                );
                while context.iteration(false) {}
                assert!(called.get());
            }
        })
        .unwrap();

    assert!(launcher.launched().is_empty());
}

#[test]
fn pointer_confirmation_fails_closed_when_browser_disappears_or_pane_invalidates() {
    let launcher = FakeLauncher::new();
    let link = links::recognise_plain("https://alderlinux.org/").unwrap();
    let apps = alder_terminal_model::fixtures::browser_apps();
    let offer = link.offer(&apps).unwrap();

    let context = glib::MainContext::new();
    context
        .with_thread_default(|| {
            // Case 1: browser disappears before confirmation completes.
            let sink = launcher.clone();
            let target = link.clone();
            let mut pointer = Pointer::default();
            pointer.confirm(
                Shown {
                    offer: offer.clone(),
                    link: link.clone(),
                },
                std::future::ready(Some(Snapshot::default())),
                move || Some(target),
                Rc::new(move |handoff| assert!(handoff.deliver(&sink))),
            );
            while context.iteration(false) {}
            assert!(launcher.launched().is_empty());

            // Case 2: pane invalidates (output changed / scrolled / unmapped) while confirmation is pending.
            for invalidate in [false, true] {
                let local_launcher = FakeLauncher::new();
                let sink = local_launcher.clone();
                let target = link.clone();
                let apps_clone = apps.clone();
                let mut pointer = Pointer::default();
                let resume = Rc::new(RefCell::new(None));
                let pending = resume.clone();
                pointer.confirm(
                    Shown {
                        offer: offer.clone(),
                        link: link.clone(),
                    },
                    async move {
                        std::future::poll_fn(|cx| {
                            if pending.borrow().is_some() {
                                return std::task::Poll::Ready(());
                            }
                            *pending.borrow_mut() = Some(cx.waker().clone());
                            std::task::Poll::Pending
                        })
                        .await;
                        Some(apps_clone)
                    },
                    move || Some(target),
                    Rc::new(move |handoff| assert!(handoff.deliver(&sink))),
                );
                while context.iteration(false) {}
                let waker = resume.borrow().clone().unwrap();
                pointer.leave();
                if invalidate {
                    pointer.invalidate();
                }
                waker.wake();
                while context.iteration(false) {}
                assert_eq!(local_launcher.launched().len(), usize::from(!invalidate));
            }
        })
        .unwrap();
}

#[test]
fn handoff_refuses_non_url_launches() {
    let launcher = FakeLauncher::new();
    let non_url = Handoff {
        launch: Launch::Door(alder_apps::door::Door::Groves(
            groves_core::kernel::GroveName::parse("work").unwrap(),
        )),
    };
    assert!(!non_url.deliver(&launcher));
    assert!(launcher.launched().is_empty());
}

#[test]
fn keyboard_chooser_exposes_destinations_revalidates_and_handles_unavailable_browser() {
    let plain = links::recognise_plain("https://alderlinux.org/release-notes").unwrap();
    let osc8 = links::recognise_osc8("https://target.example/actual").unwrap();
    let located = vec![
        LocatedLink {
            link: plain.clone(),
            x: 10.0,
            y: 12.0,
        },
        LocatedLink {
            link: osc8.clone(),
            x: 10.0,
            y: 36.0,
        },
    ];

    // Empty viewport -> Empty outcome.
    let empty_scan: Scan = Rc::new(Vec::new);
    let noop_hit: Hit = Rc::new(|_, _| None);
    let launcher = FakeLauncher::new();
    let sink = launcher.clone();
    let deliver: Sender = Rc::new(move |h| assert!(h.deliver(&sink)));
    assert!(matches!(
        ChooserSession::open(
            &empty_scan,
            noop_hit.clone(),
            browser_catalog(),
            deliver.clone()
        ),
        Err(ChooserOutcome::Empty)
    ));

    // Unavailable browser -> NoBrowser outcome, nothing launched.
    let rows = located.clone();
    let scan: Scan = Rc::new(move || rows.clone());
    assert!(matches!(
        ChooserSession::open(&scan, noop_hit.clone(), empty_catalog(), deliver.clone()),
        Err(ChooserOutcome::NoBrowser)
    ));
    assert!(launcher.launched().is_empty());

    // Happy path: scripted grid reports both links, keyboard activation revalidates and launches chosen item.
    let live_grid: Rc<RefCell<Vec<LocatedLink>>> = Rc::new(RefCell::new(located));
    let grid_for_hit = live_grid.clone();
    let hit: Hit = Rc::new(move |x, y| {
        grid_for_hit
            .borrow()
            .iter()
            .find(|item| (item.x - x).abs() < 0.5 && (item.y - y).abs() < 0.5)
            .map(|item| item.link.clone())
    });
    let session = ChooserSession::open(&scan, hit.clone(), browser_catalog(), deliver.clone())
        .expect("chooser ready");
    assert_eq!(session.items().len(), 2);
    assert_eq!(
        session.items()[1].0.link.accessible_label(),
        "Open https://target.example/actual in Browser"
    );

    // Activate OSC 8 item (index 1) -> launches its actual destination.
    assert_eq!(session.activate(1), ChooserOutcome::Delivered);
    assert_eq!(launcher.launched(), [Launch::OpenUrl(osc8.url().clone())]);

    // Mutate grid so item 0's cell now holds a different target -> activation fails closed (Stale).
    live_grid.borrow_mut()[0].link = links::recognise_plain("https://changed.example/").unwrap();
    assert_eq!(session.activate(0), ChooserOutcome::Stale);
    assert_eq!(launcher.launched().len(), 1);

    // Clear grid so item 1 disappears -> activation fails closed (Stale).
    live_grid.borrow_mut().clear();
    assert_eq!(session.activate(1), ChooserOutcome::Stale);
    assert_eq!(launcher.launched().len(), 1);
}
