//! The D-Bus interface `dev.alderlinux.Groves1` (see `data/dev.alderlinux.Groves1.xml`) as the
//! window serves it on the application's own session-bus connection, so no extra bus name or
//! permission is needed. It is served with or without a window (`crate::app::keep_serving`).
//!
//! Reading a call, answering from the rows and registering the object are `groves-host`'s, shared
//! with the toolkit-free service host; this module hands the acts (start, stop, rebuild) to the
//! window's message queue.

use crate::app::Msg;
use groves_host::bridge::Served;
use groves_host::iface::{self, Act, Answer, Directory};
use groves_service::snapshot::{announcements, Entry};
use relm4::gtk::gio::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub use groves_host::iface::Records;

/// Owns the registration and the last published rows.
#[derive(Default)]
pub struct Bridge {
    served: Option<Served>,
    shared: Rc<RefCell<Directory>>,
}

impl Bridge {
    /// Publish what the backup methods answer from.
    pub fn set_records(&mut self, records: Records) {
        self.shared.borrow_mut().records = records;
    }

    /// Register the object on the application's connection (once it has one).
    pub fn register(&mut self, sender: &relm4::Sender<Msg>) {
        let Some(conn) = relm4::main_application().dbus_connection() else {
            tracing::warn!("no session bus: the D-Bus interface is not served");
            return;
        };
        let shared = self.shared.clone();
        let tx = sender.clone();
        let served = Served::register(&conn, iface::WINDOW_VERSION, move |method, params| {
            // A call is activity: it restarts the idle timer (a hold taken and let go).
            drop(relm4::main_application().hold());
            let call = iface::parse(method, params)?;
            match iface::answer(&shared.borrow(), call, crate::app::new_id)? {
                Answer::Reply(reply) => Ok(reply.to_variant()),
                // The jobs contract (version 4) belongs to the service host: until the cutover
                // (#960) this window serves version 3, and a caller finds the methods absent.
                Answer::Service(_) => Err(iface::Fault::unknown_method(method)),
                Answer::Act(act) => {
                    tx.emit(match act {
                        Act::Start(id) => Msg::Start(id),
                        Act::Stop(id) => Msg::Stop(id),
                        Act::OpenTerminal(id) => Msg::OpenTerminal(id),
                        Act::Rebuild(def) => Msg::Rebuild(*def),
                    });
                    Ok(None)
                }
            }
        });
        match served {
            Ok(served) => self.served = Some(served),
            Err(e) => tracing::warn!("could not serve {}: {e}", iface::INTERFACE),
        }
    }

    /// Publish the current list and emit a signal for each difference.
    pub fn publish(&mut self, now: Vec<Entry>) {
        let before = std::mem::replace(&mut self.shared.borrow_mut().entries, now.clone());
        if let Some(served) = &self.served {
            served.announce(&announcements(&before, &now));
        }
    }
}
