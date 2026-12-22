//! The sending side of [`model::ending`]: carry out its commands (window
//! close requests to KWin, signals), show its dialog, and nothing else. The dialog's Force quit handler here is the one
//! place a [`ForceQuitPermit`] is made.
use std::{cell::RefCell, collections::BTreeSet, rc::Rc, time::Instant};

use alder_admin_client::{BusSignals, Client};
use alder_proc::end::ForceQuitPermit;
use alder_proc::{Delivery, Millis, ProcError, ProcessRef, Signal, Signals};
use alder_procfs::ProcFs;
use alder_ui::widgets;
use libadwaita::{self as adw, gio, glib, prelude::*};

use crate::model::ending::{Command, Ending, Event, JobId, Outcome, Route};

/// The window list's numbers for these processes.
fn pids(processes: &[ProcessRef]) -> BTreeSet<u32> {
    processes.iter().map(|p| p.pid.get()).collect()
}

/// Ask their windows to close, when `close`, and say how many there are.
/// Nothing where KWin's window list cannot be read.
fn windows(processes: &[ProcessRef], close: bool) -> Option<usize> {
    let read = || -> Result<usize, alder_kwin::Error> {
        let mut list = alder_kwin::connect()?;
        let windows = list.windows_of(&pids(processes));
        if close {
            for &window in &windows {
                list.close(window);
            }
            list.sync()?;
        }
        Ok(windows.len())
    };
    read()
        .inspect_err(|error| tracing::warn!(%error, "cannot read the window list"))
        .ok()
}

/// Deliver one signal to exactly this process (PS2 is the adapter's).
fn send(process: ProcessRef, route: Route, signal: Signal) -> Result<Delivery, ProcError> {
    match route {
        Route::User => ProcFs::new("/proc").send(process, signal),
        Route::Admin => {
            let client = Client::connect().map_err(|_error| ProcError::Unavailable)?;
            BusSignals::new(client).send(process, signal)
        }
    }
}

pub struct Ender {
    ending: RefCell<Ending>,
    started: Instant,
    /// Sample data: nothing is ever signalled.
    fixture: bool,
    window: glib::WeakRef<adw::ApplicationWindow>,
    dialog: RefCell<Option<(JobId, adw::Dialog)>>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Ender {
    pub fn new(window: &adw::ApplicationWindow, ending: Ending, fixture: bool) -> Rc<Self> {
        Rc::new(Self {
            ending: RefCell::new(ending),
            started: Instant::now(),
            fixture,
            window: window.downgrade(),
            dialog: RefCell::default(),
            changed: RefCell::default(),
        })
    }

    /// Call `redraw` after every step.
    pub fn on_change(&self, redraw: impl Fn() + 'static) {
        self.changed.replace(Some(Rc::new(redraw)));
    }

    /// Read what the rows show.
    pub fn with<T>(&self, read: impl FnOnce(&Ending) -> T) -> T {
        read(&self.ending.borrow())
    }

    pub fn now(&self) -> Millis {
        Millis::new(u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX))
    }

    pub fn step(self: &Rc<Self>, event: Event) {
        let commands = self.ending.borrow_mut().step(event);
        for command in commands {
            self.run(command);
        }
        self.close_stale();
        let changed = self.changed.borrow().clone();
        if let Some(changed) = changed {
            changed();
        }
    }

    fn run(self: &Rc<Self>, command: Command) {
        match command {
            Command::Send {
                job,
                process,
                route,
                signal,
            } => {
                let fixture = self.fixture;
                let weak = Rc::downgrade(self);
                glib::spawn_future_local(async move {
                    let result = if fixture {
                        Ok(Delivery::Sent)
                    } else {
                        gio::spawn_blocking(move || send(process, route, signal))
                            .await
                            .unwrap_or(Err(ProcError::Unavailable))
                    };
                    let outcome = result.map_or_else(
                        |error| {
                            tracing::warn!(%error, "signal not sent");
                            Outcome::Refused
                        },
                        Outcome::Delivered,
                    );
                    if let Some(ender) = weak.upgrade() {
                        let now = ender.now();
                        ender.step(Event::Delivered {
                            job,
                            process,
                            signal,
                            outcome,
                            now,
                        });
                    }
                });
            }
            Command::CloseWindows { job, processes } => {
                self.ask(processes, true, move |windows, now| Event::Asked {
                    job,
                    windows,
                    now,
                });
            }
            Command::Look { job, processes } => {
                self.ask(processes, false, move |windows, _| Event::Looked {
                    job,
                    windows,
                });
            }
            Command::Offer(job) => self.offer(job),
            Command::Refused(title) => {
                if let Some(window) = self.window.upgrade() {
                    let dialog = adw::AlertDialog::new(
                        Some(&format!("Could not end {title}")),
                        Some("It is still running."),
                    );
                    dialog.add_response("close", "Close");
                    dialog.present(Some(&window));
                }
            }
        }
    }

    /// Go to the window list off the main thread and report back.
    fn ask(
        self: &Rc<Self>,
        processes: Vec<ProcessRef>,
        close: bool,
        answer: impl FnOnce(Option<usize>, Millis) -> Event + 'static,
    ) {
        let fixture = self.fixture;
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let found = if fixture {
                Some(0)
            } else {
                gio::spawn_blocking(move || windows(&processes, close))
                    .await
                    .unwrap_or(None)
            };
            if let Some(ender) = weak.upgrade() {
                let now = ender.now();
                ender.step(answer(found, now));
            }
        });
    }

    /// One dialog at a time; a job that has one already, or waits behind
    /// another, keeps its row's Force quit.
    fn offer(self: &Rc<Self>, job: JobId) {
        if self.dialog.borrow().is_some() {
            return;
        }
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let offer = self.with(|e| e.offer(job));
        let offer = match offer {
            Ok(Some(offer)) => offer,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(%error, "cannot offer Force quit");
                return;
            }
        };
        let dialog = adw::Dialog::new();
        let weak = Rc::downgrade(self);
        let shown = dialog.downgrade();
        let processes = offer.processes;
        let body = widgets::confirm(&offer.confirm, move |answer| {
            let Some(ender) = weak.upgrade() else { return };
            if answer.as_str() == "force" {
                let permits = processes
                    .iter()
                    .map(|&p| ForceQuitPermit::confirmed(p))
                    .collect();
                let now = ender.now();
                ender.step(Event::ForceQuit { job, permits, now });
            }
            if let Some(dialog) = shown.upgrade() {
                dialog.close();
            }
        });
        dialog.set_child(Some(&body));
        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(ender) = weak.upgrade() {
                ender.dialog.borrow_mut().take();
            }
        });
        self.dialog.replace(Some((job, dialog.clone())));
        dialog.present(Some(&window));
    }

    /// Take down a dialog whose app has meanwhile gone.
    fn close_stale(&self) {
        let open = self.dialog.borrow().clone();
        if let Some((job, dialog)) = open
            && !matches!(self.with(|e| e.offer(job)), Ok(Some(_)))
        {
            dialog.close();
        }
    }
}
