//! `alder-screenshot`: Print saves every screen and Alt+Print the focused window to
//! `~/Pictures/Screenshots`, copies the picture, and says so with a toast (#1356).
//!
//! A resident process, because a Wayland clipboard lives in the process that set it and the
//! toast's buttons are answered here. It serves no bus name and takes no requests but the two
//! global shortcuts. What may be captured, where it goes and what is said are
//! `alder_shell_model::screenshot`'s decisions; this crate talks to KWin, the locker, the
//! filesystem and the notification service.

mod disk;
mod shortcuts;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use alder_apps::open::{Launch, Launcher, Url};
use alder_apps_gio::GioLauncher;
use alder_kwin::thumbnail::{self, Format, Shot, Thumbnail};
use alder_shell_model::screenshot::{
    APP_ID, CaptureError, Effect, Event, Lock, Outcome, Stamp, State, Target, folder, save, step,
    toast,
};
use gtk4::gio::prelude::*;
use gtk4::glib::variant::ToVariant;
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const SCREENSAVER: &str = "org.freedesktop.ScreenSaver";

struct App {
    conn: gio::DBusConnection,
    state: Cell<State>,
    /// Which run an answer belongs to: an answer of an earlier one is dropped.
    run: Cell<u64>,
    held: RefCell<Option<Thumbnail>>,
    /// The latest toasts and the file each one's buttons act on, oldest first: an older one is
    /// still in the notification centre.
    said: RefCell<VecDeque<(u32, PathBuf)>>,
}

/// Feed the machine and carry out what it asks.
fn send(app: &Rc<App>, event: Event) {
    let before = app.state.get();
    let (next, effect) = step(before, event);
    app.state.set(next);
    if before == State::Idle && next != State::Idle {
        app.run.set(app.run.get().wrapping_add(1));
    }
    match effect {
        Some(effect) => carry_out(app, effect),
        None if next == State::Idle && before != State::Idle => {
            tracing::info!("the screen is locked: nothing is captured");
        }
        None => {}
    }
}

/// An answer to something run `run` asked.
fn answer(app: &Rc<App>, run: u64, event: Event) {
    if app.run.get() == run {
        send(app, event);
    }
}

fn carry_out(app: &Rc<App>, effect: Effect) {
    let app = app.clone();
    let run = app.run.get();
    match effect {
        Effect::QueryLock => {
            alder_ui::tasks::spawn_local(async move {
                let lock = locked(&app.conn).await;
                answer(&app, run, Event::Lock(lock));
            });
        }
        Effect::Capture(target) => {
            alder_ui::tasks::spawn_local(async move {
                let shot = match target {
                    Target::Screen => Shot::Workspace,
                    Target::Window => Shot::ActiveWindow,
                };
                let got = thumbnail::capture(&app.conn, shot).await;
                if app.run.get() != run {
                    return;
                }
                let got = match got {
                    Ok(picture) => {
                        app.held.replace(Some(picture));
                        Ok(())
                    }
                    Err(e) => {
                        tracing::warn!("capture: {e}");
                        Err(match e {
                            thumbnail::CaptureError::NoWindow => CaptureError::NoWindow,
                            thumbnail::CaptureError::Failed(_) => CaptureError::Failed,
                        })
                    }
                };
                answer(&app, run, Event::Captured(got));
                // A run that ended meanwhile keeps no picture.
                if app.state.get() == State::Idle {
                    app.held.take();
                }
            });
        }
        Effect::Deliver => {
            let Some(picture) = app.held.take() else {
                return;
            };
            alder_ui::tasks::spawn_local(async move {
                let outcome = alder_ui::tasks::spawn_blocking(move || deliver(picture))
                    .await
                    .unwrap_or(Outcome::NotTaken(CaptureError::Failed));
                say(&app, &outcome).await;
            });
        }
        Effect::Discard => {
            app.held.take();
        }
        Effect::Failed(why) => {
            alder_ui::tasks::spawn_local(async move {
                say(&app, &Outcome::NotTaken(why)).await;
            });
        }
    }
}

async fn locked(conn: &gio::DBusConnection) -> Lock {
    let reply = conn
        .call_future(
            Some(SCREENSAVER),
            "/ScreenSaver",
            SCREENSAVER,
            "GetActive",
            None,
            None,
            gio::DBusCallFlags::NONE,
            2000,
        )
        .await;
    match reply.map(|r| r.child_value(0).get::<bool>()) {
        Ok(Some(false)) => Lock::Unlocked,
        Ok(Some(true)) => Lock::Locked,
        Ok(None) => Lock::Unknown,
        Err(e) => {
            tracing::warn!("is the screen locked: {e}");
            Lock::Unknown
        }
    }
}

fn png(picture: Thumbnail) -> Arc<[u8]> {
    let format = match picture.format {
        Format::Rgb32 => gdk::MemoryFormat::B8g8r8x8,
        Format::Argb32 => gdk::MemoryFormat::B8g8r8a8,
        Format::Argb32Premultiplied => gdk::MemoryFormat::B8g8r8a8Premultiplied,
        Format::Rgbx8888 => gdk::MemoryFormat::R8g8b8x8,
        Format::Rgba8888 => gdk::MemoryFormat::R8g8b8a8,
        Format::Rgba8888Premultiplied => gdk::MemoryFormat::R8g8b8a8Premultiplied,
    };
    let stride = picture.stride;
    let texture = gdk::MemoryTexture::new(
        picture.width,
        picture.height,
        format,
        &glib::Bytes::from_owned(picture.bytes),
        stride,
    );
    Arc::from(&texture.save_to_png_bytes()[..])
}

fn now() -> Option<Stamp> {
    let t = glib::DateTime::now_local().ok()?;
    let small = |n: i32| u8::try_from(n).ok();
    Some(Stamp {
        year: t.year(),
        month: small(t.month())?,
        day: small(t.day_of_month())?,
        hour: small(t.hour())?,
        minute: small(t.minute())?,
        second: small(t.second())?,
    })
}

/// Encode, copy and save. Copied first, so a full disk still leaves the picture to paste.
fn deliver(picture: Thumbnail) -> Outcome {
    let png = png(picture);
    let copied = match alder_kwin::clipboard::copy_png(png.clone()) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!("clipboard: {e}");
            false
        }
    };
    let pictures = glib::user_special_dir(glib::UserDirectory::Pictures);
    let into = folder(pictures.as_deref(), &glib::home_dir());
    let Some(at) = now() else {
        return Outcome::NotSaved {
            why: alder_shell_model::screenshot::WriteError::Other,
            copied,
        };
    };
    match save(&mut disk::Disk, &into, at, &png) {
        Ok(path) => Outcome::Saved { path, copied },
        Err(why) => {
            tracing::warn!("saving into {}: {why:?}", into.display());
            Outcome::NotSaved { why, copied }
        }
    }
}

/// How many toasts keep working buttons.
const REMEMBERED: usize = 32;

/// One toast for one press. Not a replacement of the last one: the service updates a replaced
/// notification where it is, so one that has left the screen would not be seen again.
async fn say(app: &App, outcome: &Outcome) {
    let t = toast(outcome);
    let actions: Vec<&str> = if t.file.is_some() {
        vec!["files", "Show in Files", "open", "Open"]
    } else {
        Vec::new()
    };
    let hints = HashMap::from([("desktop-entry".to_owned(), APP_ID.to_variant())]);
    let args = (
        "Screenshot",
        0u32,
        "image-symbolic",
        t.title,
        t.body.as_str(),
        actions,
        hints,
        -1i32,
    )
        .to_variant();
    let reply = app
        .conn
        .call_future(
            Some(NOTIFICATIONS),
            NOTIFICATIONS_PATH,
            NOTIFICATIONS,
            "Notify",
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            5000,
        )
        .await;
    match reply.map(|r| r.child_value(0).get::<u32>()) {
        Ok(Some(id)) => {
            if let Some(file) = t.file {
                let mut said = app.said.borrow_mut();
                said.push_back((id, file));
                while said.len() > REMEMBERED {
                    said.pop_front();
                }
            }
        }
        Ok(None) => tracing::warn!("the notification service answered no id"),
        Err(e) => tracing::warn!("no toast: {e}"),
    }
}

/// A button of the toast.
fn act(app: &App, id: u32, key: &str) {
    let found = app.said.borrow().iter().rev().find(|s| s.0 == id).cloned();
    let Some((_, path)) = found else {
        return;
    };
    let launch = match key {
        "files" => Some(Launch::ShowItems(vec![path])),
        "open" => Url::parse(&gio::File::for_path(&path).uri()).map(Launch::OpenUrl),
        _ => None,
    };
    if let Some(launch) = launch
        && let Err(e) = GioLauncher::without_token().launch(&launch)
    {
        tracing::warn!("{key}: {e}");
    }
}

fn main() -> glib::ExitCode {
    // Logging comes first, so everything after it can be diagnosed. It fails only if a logger is
    // already installed, which a fresh process cannot have.
    let _sink = alder_log::init(&alder_domain::AppId::new(APP_ID));
    let conn = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("no session bus: {e}");
            return glib::ExitCode::FAILURE;
        }
    };
    let app = Rc::new(App {
        conn: conn.clone(),
        state: Cell::new(State::Idle),
        run: Cell::new(0),
        held: RefCell::new(None),
        said: RefCell::new(VecDeque::new()),
    });

    let a = app.clone();
    let locking = conn.subscribe_to_signal(
        Some(SCREENSAVER),
        Some(SCREENSAVER),
        Some("ActiveChanged"),
        None,
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if signal.parameters.child_value(0).get::<bool>() == Some(true) {
                send(&a, Event::Locked);
            }
        },
    );
    let a = app.clone();
    let invoked = conn.subscribe_to_signal(
        Some(NOTIFICATIONS),
        Some(NOTIFICATIONS),
        Some("ActionInvoked"),
        Some(NOTIFICATIONS_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if let Some((id, key)) = signal.parameters.get::<(u32, String)>() {
                act(&a, id, &key);
            }
        },
    );
    let a = app.clone();
    let store = alder_config_gio::Store::open();
    let followed = shortcuts::watch(&conn, &store, move |target| {
        send(&a, Event::Pressed(target))
    });

    glib::MainLoop::new(None, false).run();
    drop((locking, invoked, followed));
    glib::ExitCode::SUCCESS
}
