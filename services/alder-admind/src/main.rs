//! `alder-admind`: owns `dev.alderlinux.Admin1` on the system bus, started by the bus on the first
//! call and gone thirty seconds after the last.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use alder_admin::{AsyncBackend, AsyncService};
use alder_admin_client::{BUS_NAME, serve};
use alder_admind::{Polkit, RealProcs, TracingJournal};
use tauten::cap::MonotonicClock;

/// Without a call for this long, the service has no reason to stay.
const IDLE_EXIT: Duration = Duration::from_secs(30);

#[tauten::startup]
fn main() -> glib::ExitCode {
    let clock = MonotonicClock::system();
    let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Admind"));
    let system = match gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("no system bus: {e}");
            return glib::ExitCode::FAILURE;
        }
    };
    let backend: Rc<dyn AsyncBackend> = Rc::new(AsyncService::new(
        RealProcs::new("/proc"),
        Polkit::new(system),
        TracingJournal,
    ));

    let main_loop = glib::MainLoop::new(None, false);
    let last = Rc::new(Cell::new(clock.now()));
    let depth = Rc::new(Cell::new(0u32));
    let busy: Rc<dyn Fn(bool)> = {
        let (last, depth) = (Rc::clone(&last), Rc::clone(&depth));
        Rc::new(move |on| {
            depth.set(if on {
                depth.get().saturating_add(1)
            } else {
                depth.get().saturating_sub(1)
            });
            last.set(clock.now());
        })
    };
    let served = RefCell::new(None);
    gio::bus_own_name(
        gio::BusType::System,
        BUS_NAME,
        gio::BusNameOwnerFlags::NONE,
        move |conn, _| match serve(&conn, Rc::clone(&backend), Some(Rc::clone(&busy))) {
            Ok(s) => *served.borrow_mut() = Some(s),
            Err(e) => {
                tracing::error!("cannot export the object: {e}");
                std::process::exit(1);
            }
        },
        |_, name| tracing::info!("owns {name}"),
        |_, name| {
            tracing::error!("lost {name}; exiting");
            std::process::exit(1);
        },
    );
    let quit = main_loop.clone();
    glib::timeout_add_seconds_local(5, move || {
        if depth.get() == 0 && clock.elapsed_since(last.get()) > IDLE_EXIT {
            quit.quit();
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
    main_loop.run();
    glib::ExitCode::SUCCESS
}
