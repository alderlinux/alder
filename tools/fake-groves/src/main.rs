//! `fake-groves [name:state:image:updates ...]`: owns `dev.alderlinux.Groves` on the session bus and
//! answers `dev.alderlinux.Groves1` with fixture groves. Dev-only: it is not in any image and
//! starts nothing; `Start`, `Stop` and `OpenTerminal` succeed and change nothing. `cargo xtask
//! shot --with target/debug/fake-groves` runs it on the shot's private bus.
//!
//! Without arguments the fixtures are `rust` (running, 14 updates) and `web` (stopped). An argument
//! is `name:state[:image[:updates]]`, in the interface's words (`running`, `stopped`, ...); the
//! first is the default grove.

use gio::prelude::*;
use std::{cell::RefCell, rc::Rc};

const XML: &str = include_str!("../../../apps/groves/data/dev.alderlinux.Groves1.xml");
const NAME: &str = "dev.alderlinux.Groves";
const PATH: &str = "/dev/alderlinux/Groves";
const INTERFACE: &str = "dev.alderlinux.Groves1";

/// The interface's row: (name, image, state, updates, is_default).
type Row = (String, String, String, i32, bool);

fn parse(arg: &str, first: bool) -> Option<Row> {
    let mut it = arg.split(':');
    let name = it.next().filter(|n| !n.is_empty())?;
    let state = it.next().filter(|s| !s.is_empty())?;
    let image = it.next().unwrap_or("registry.fedoraproject.org/fedora:45");
    let updates = it.next().and_then(|u| u.parse().ok()).unwrap_or(-1);
    Some((name.into(), image.into(), state.into(), updates, first))
}

fn fixtures(args: &[String]) -> Vec<Row> {
    if args.is_empty() {
        return vec![
            parse("rust:running:registry.fedoraproject.org/fedora:45:14", true),
            parse("web:stopped", false),
        ]
        .into_iter()
        .flatten()
        .collect();
    }
    args.iter()
        .enumerate()
        .filter_map(|(i, a)| parse(a, i == 0))
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rows = Rc::new(RefCell::new(fixtures(&args)));
    let main_loop = glib::MainLoop::new(None, false);
    let Ok(node) = gio::DBusNodeInfo::for_xml(XML) else {
        return;
    };
    let Some(info) = node.lookup_interface(INTERFACE) else {
        return;
    };
    let served = rows.clone();
    let on_bus = move |conn: gio::DBusConnection, _: &str| {
        let rows = served.clone();
        let registered = conn
            .register_object(PATH, &info)
            .method_call(move |_, _, _, _, method, params, invocation| match method {
                "List" => invocation.return_value(Some(&(rows.borrow().clone(),).to_variant())),
                "Resources" => {
                    // A running grove has a made-up cgroup; nothing has a limit.
                    let rows: Vec<(String, String, u32, u64)> = rows
                        .borrow()
                        .iter()
                        .map(|r| {
                            let cgroup = if r.2 == "running" || r.2 == "updating" {
                                format!(
                                    "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-{}.scope",
                                    r.0
                                )
                            } else {
                                String::new()
                            };
                            (r.0.clone(), cgroup, 0, 0)
                        })
                        .collect();
                    invocation.return_value(Some(&(rows,).to_variant()));
                }
                "Start" | "Stop" | "OpenTerminal" => {
                    let known = params
                        .get::<(String,)>()
                        .is_some_and(|(n,)| rows.borrow().iter().any(|r| r.0 == n));
                    if known {
                        invocation.return_value(None);
                    } else {
                        invocation.return_dbus_error(
                            "dev.alderlinux.Groves1.Error.NotFound",
                            "there is no such grove",
                        );
                    }
                }
                other => invocation.return_dbus_error(
                    "org.freedesktop.DBus.Error.UnknownMethod",
                    &format!("no method {other}"),
                ),
            })
            .property(|_, _, _, _, _| 3u32.to_variant())
            .build();
        if registered.is_err() {
            std::process::exit(1);
        }
    };
    let quit = main_loop.clone();
    let _owner = gio::bus_own_name(
        gio::BusType::Session,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        on_bus,
        |_, _| {},
        move |_, _| quit.quit(),
    );
    main_loop.run();
}
