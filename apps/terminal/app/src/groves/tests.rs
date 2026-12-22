//! The opt-in wire test owns a private bus with no activatable services.
//! GTestDBus changes the process environment: run this test alone (see evidence).
use super::*;
use alder_terminal_model::{self as model, Command, State, Target};
use groves_client::{BUS_NAME, INTERFACE, OBJECT_PATH};
use groves_core::port::GroveState;
use libadwaita::{gio, glib::prelude::*};
use std::{cell::RefCell, time::Duration};

#[test]
fn closing_or_replacing_a_lookup_cancels_delivery() {
    glib::MainContext::new().block_on(async {
        let delivered = Rc::new(Cell::new(false));
        let signal = delivered.clone();
        let task = Task::new(async move {
            glib::timeout_future(Duration::from_millis(20)).await;
            signal.set(true);
        });
        glib::timeout_future(Duration::from_millis(1)).await;
        drop(task);
        glib::timeout_future(Duration::from_millis(40)).await;
        assert!(!delivered.get());
    });
}

fn connect(bus: &gio::TestDBus) -> gio::DBusConnection {
    gio::DBusConnection::for_address_sync(
        &bus.bus_address().unwrap(),
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
        gio::Cancellable::NONE,
    )
    .unwrap()
}

fn own(service: &gio::DBusConnection, request: bool) {
    let (method, args) = if request {
        ("RequestName", (BUS_NAME, 0u32).to_variant())
    } else {
        ("ReleaseName", (BUS_NAME,).to_variant())
    };
    let reply = service
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            1000,
            gio::Cancellable::NONE,
        )
        .unwrap();
    assert_eq!(reply.get::<(u32,)>(), Some((1,)));
}

#[derive(Default)]
struct Script {
    calls: RefCell<Vec<(String, bool)>>,
    running: Cell<bool>,
    starting: Cell<u8>,
    empty: Cell<bool>,
    replace_after_list: Cell<bool>,
    refuse: Cell<bool>,
    delayed: RefCell<Option<gio::DBusMethodInvocation>>,
    hold: Cell<bool>,
}

impl Script {
    fn register(self: &Rc<Self>, service: &gio::DBusConnection) -> gio::RegistrationId {
        let xml = include_str!("../../../../groves/data/dev.alderlinux.Groves1.xml");
        let node = gio::DBusNodeInfo::for_xml(xml).unwrap();
        let info = node.lookup_interface(INTERFACE).unwrap();
        let script = self.clone();
        service
            .register_object(OBJECT_PATH, &info)
            .method_call(move |_, _, _, _, method, args, reply| {
                let no_activation = reply
                    .message()
                    .flags()
                    .contains(gio::DBusMessageFlags::NO_AUTO_START);
                script
                    .calls
                    .borrow_mut()
                    .push((method.into(), no_activation));
                match method {
                    "List" if script.starting.get() > 0 => {
                        script.starting.set(script.starting.get().saturating_sub(1));
                        reply.return_dbus_error(
                            "org.freedesktop.DBus.Error.UnknownObject",
                            "starting",
                        );
                    }
                    "List" if script.hold.get() => {
                        script.delayed.replace(Some(reply));
                    }
                    "List" => script.list(reply),
                    "Start" if script.refuse.get() => {
                        reply.return_dbus_error("dev.alderlinux.Groves1.Error.Refused", "refused");
                    }
                    "Start" if args.get::<(String,)>() == Some(("work".into(),)) => {
                        reply.return_value(None)
                    }
                    _ => reply.return_dbus_error(
                        "org.freedesktop.DBus.Error.UnknownMethod",
                        "unexpected call",
                    ),
                }
            })
            .build()
            .unwrap()
    }

    fn list(&self, reply: gio::DBusMethodInvocation) {
        let state = if self.running.get() {
            "running"
        } else {
            "stopped"
        };
        let other = if self.replace_after_list.replace(false) {
            "gone"
        } else {
            "other"
        };
        let rows = if self.empty.replace(false) {
            vec![]
        } else {
            vec![
                (other, "image", "running", -1, false),
                ("work", "image", state, -1, true),
            ]
        };
        reply.return_value(Some(&(rows,).to_variant()));
    }
}

async fn until(done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !done() {
        assert!(Instant::now() < end);
        glib::timeout_future(Duration::from_millis(5)).await;
    }
}

// This context stands in for GTK. It also serves the scripted replies, so
// blocking it for a single call would time out the test.
#[test]
fn private_bus_lookup_start_and_revalidation() {
    if std::env::var("ALDER_TEST_GROVES").as_deref() != Ok("1") {
        return;
    }
    let bus = gio::TestDBus::new(gio::TestDBusFlags::NONE);
    bus.up();
    glib::MainContext::new().block_on(exercise(&bus));
    bus.down();
}

async fn exercise(bus: &gio::TestDBus) {
    let client = connect(bus);
    let service = connect(bus);
    let script = Rc::new(Script::default());
    let registration = script.register(&service);
    let pool = Lookups::default();
    let begin = || pool.begin(client.clone()).unwrap();
    let end = || Instant::now() + WAIT;
    let (unavailable, _) = Read::Default.answer(Some(&begin()), end()).await;
    assert!(matches!(
        model::step(State::default(), unavailable).1,
        Command::Start(_, Target::Host)
    ));
    own(&service, true);
    script.empty.set(true);
    let lookup = begin();
    let (answer, snapshot) = Read::Default.answer(Some(&lookup), end()).await;
    let menu = model::step(State::default(), Event::TargetsChanged(snapshot.unwrap())).0;
    assert_eq!(menu.menu_choice(model::MenuKey::Number(1)), None);
    assert!(
        matches!(menu.menu_choice(model::MenuKey::Number(2)), Some(Event::ChooseGrove(name)) if name.as_str() == "other")
    );
    assert_eq!(
        *script.calls.borrow(),
        [("List".into(), false), ("List".into(), true)]
    );
    let (initial, Command::WatchGrove(pane, name)) = model::step(State::default(), answer) else {
        panic!("not waiting")
    };
    let state = Rc::new(RefCell::new(initial));
    let pending = Rc::new(RefCell::new(None::<Pending>));
    let sink = state.clone();
    let handle = Rc::downgrade(&pending);
    let launched = Rc::new(RefCell::new(None));
    let output = launched.clone();
    let send = Rc::new(move |event| {
        let (next, command) = model::step(sink.take(), event);
        sink.replace(next);
        let handle = handle.upgrade().unwrap();
        match command {
            Command::StartGrove(_) => handle.borrow().as_ref().unwrap().start(),
            Command::Start(id, target) => {
                output.replace(Some((id, target)));
                handle.take();
            }
            Command::None => (),
            other => panic!("unexpected {other:?}"),
        }
    });
    pending.replace(Some(Pending::new(pane, name.clone(), lookup, end(), send)));
    until(|| script.calls.borrow().len() >= 5).await;
    assert!(launched.borrow().is_none());
    assert_eq!(
        script.calls.borrow()[2..],
        [
            ("List".into(), true),
            ("Start".into(), true),
            ("List".into(), true)
        ]
    );
    script.running.set(true);
    service
        .emit_signal(
            None,
            OBJECT_PATH,
            INTERFACE,
            "GroveChanged",
            Some(&("work", "running", -1).to_variant()),
        )
        .unwrap();
    until(|| launched.borrow().is_some()).await;
    assert!(
        matches!(launched.take(), Some((id, Target::Grove { name: target, .. })) if id == pane && name == target)
    );
    assert_eq!(
        script
            .calls
            .borrow()
            .iter()
            .filter(|(call, _)| call == "Start")
            .count(),
        1
    );
    // A fresh named request (split or shortcut) can encounter a service
    // whose object and then list are not ready yet. Only discovery activates.
    let fresh = begin();
    let offset = script.calls.borrow().len();
    script.starting.set(2);
    script.empty.set(true);
    let deadline = Instant::now() + INITIAL;
    let rows = fresh.rows(Some(&name), deadline).await.unwrap();
    assert!(rows.iter().any(|row| row.name == name));
    assert_eq!(
        script.calls.borrow()[offset..],
        [
            ("List".into(), false),
            ("List".into(), false),
            ("List".into(), false),
            ("List".into(), true),
        ]
    );
    drop(fresh);
    // Position two holds a different name on delivery. No replacement or host.
    script.replace_after_list.set(true);
    let numbered = begin();
    let list = numbered.rows(None, end()).await.unwrap();
    let menu = model::step(menu, Event::TargetsChanged(list)).0;
    let selected = menu.menu_choice(model::MenuKey::Number(2)).unwrap();
    let (_, Command::ReadGrove(target, place)) = model::step(menu, selected) else {
        panic!("no named choice")
    };
    let (choice, _) = Read::Named(target, place)
        .answer(Some(&numbered), end())
        .await;
    drop(numbered);
    assert!(matches!(&choice, Event::GroveRead(name, _, _) if name.as_str() == "gone"));
    assert!(matches!(
        model::step(State::default(), choice).1,
        Command::Notice(_)
    ));
    let chosen = begin();
    assert!(chosen.rows(None, end()).await.is_some());
    service
        .emit_signal(
            None,
            OBJECT_PATH,
            INTERFACE,
            "GroveRemoved",
            Some(&("work",).to_variant()),
        )
        .unwrap();
    // The service still returns a running row of the same name. It is not this choice.
    assert_eq!(chosen.rows(Some(&name), end()).await, None);
    // Lose the owner during a pending read, then return the old running row.
    let old = begin();
    assert!(old.rows(None, end()).await.is_some());
    script.hold.set(true);
    let status = Rc::new(RefCell::new(None));
    let result = status.clone();
    let waiting = Pending::new(
        pane,
        name.clone(),
        old,
        end(),
        Rc::new(move |event| {
            result.replace(Some(event));
        }),
    );
    until(|| script.delayed.borrow().is_some()).await;
    own(&service, false);
    own(&service, true);
    script.hold.set(false);
    script.list(script.delayed.take().unwrap());
    until(|| status.borrow().is_some()).await;
    assert_eq!(status.take(), Some(Event::GroveStatus(pane, None)));
    drop(waiting);
    let next = begin();
    let rows = next.rows(None, end()).await.unwrap();
    assert!(
        rows.iter()
            .any(|row| row.state == GroveState::Running && row.name == name)
    );
    assert!(next.rows(Some(&name), end()).await.is_some());
    script.refuse.set(true);
    assert!(next.start(name.clone(), end()).await.is_none());
    script.hold.set(true);
    let deadline = Instant::now() + Duration::from_millis(100);
    assert_eq!(next.rows(Some(&name), deadline).await, None);
    assert!(script.delayed.borrow().is_some());
    script.list(script.delayed.take().unwrap());
    let closed = begin();
    let delivered = Rc::new(Cell::new(false));
    let signal = delivered.clone();
    let pending = Pending::new(
        pane,
        name,
        closed,
        end(),
        Rc::new(move |_| signal.set(true)),
    );
    until(|| script.delayed.borrow().is_some()).await;
    drop(pending);
    script.list(script.delayed.take().unwrap());
    drop((next, chosen));
    until(|| pool.idle()).await;
    assert!(!delivered.get());
    service.unregister_object(registration).unwrap();
}
