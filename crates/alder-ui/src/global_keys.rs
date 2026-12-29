//! Telling KWin about a global shortcut until it takes it (#1470).
//!
//! A slow session start answers a registration late, and a key that was never set stays dead until
//! the next login. So a registration that fails is tried again, a fixed number of times, and each
//! time `org.kde.kglobalaccel` appears it starts over, which covers a restart of KWin. Once KWin
//! has taken it no timer is left (#1459).

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib::variant::ToVariant;
use gtk4::{gio, glib};

const NAME: &str = "org.kde.kglobalaccel";
/// `SetPresent | NoAutoloading`: the caller says what the keys are, not what KWin remembers.
pub const SET_PRESENT_NO_AUTOLOAD: u32 = 2 | 4;

/// The pause after the first failure, the second and so on: about five minutes in all.
const PAUSES: [Duration; 10] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(16),
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(60),
    Duration::from_secs(60),
    Duration::from_secs(60),
];

type Attempt = Rc<dyn Fn() -> Pin<Box<dyn Future<Output = bool>>>>;

async fn call_kglobalaccel(
    conn: &gio::DBusConnection,
    method: &str,
    args: glib::Variant,
) -> Result<(), glib::Error> {
    conn.call_future(
        Some(NAME),
        "/kglobalaccel",
        "org.kde.KGlobalAccel",
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        2000,
    )
    .await
    .map(drop)
}

/// Asynchronously register one action and its key sequences with KWin's `kglobalaccel`
/// (`doRegister` followed by `setShortcutKeys`), never blocking the GTK main thread (#1485).
pub async fn register_shortcut(
    conn: &gio::DBusConnection,
    ids: [&str; 4],
    sequences: Vec<(Vec<i32>,)>,
) -> Result<(), glib::Error> {
    let ids_vec: Vec<String> = ids.into_iter().map(str::to_owned).collect();
    call_kglobalaccel(conn, "doRegister", (ids_vec.clone(),).to_variant()).await?;
    call_kglobalaccel(
        conn,
        "setShortcutKeys",
        (ids_vec, sequences, SET_PRESENT_NO_AUTOLOAD).to_variant(),
    )
    .await
}

/// Call `attempt` until it succeeds, with `pauses` between the tries, for as long as `current`
/// still says `round`. It gives up after the last pause.
fn drive(current: Rc<Cell<u64>>, round: u64, pauses: &'static [Duration], attempt: Attempt) {
    if current.get() != round {
        return;
    }
    let future = attempt();
    crate::tasks::spawn_local(async move {
        if future.await || current.get() != round {
            return;
        }
        let Some((pause, rest)) = pauses.split_first() else {
            tracing::error!("kglobalaccel did not take a shortcut; it stays unset");
            return;
        };
        glib::timeout_add_local_once(*pause, move || drive(current, round, rest, attempt));
    });
}

/// The registration of one process's keys.
#[derive(Clone)]
pub struct Registration {
    /// Which round of tries is current: the timer of an older one does nothing.
    rounds: Rc<Cell<u64>>,
    attempt: Attempt,
}

impl Registration {
    /// Register whenever KWin's service appears, for as long as the process lives. `attempt` tells
    /// KWin everything asynchronously and resolves to `false` when KWin did not take it all; it
    /// must be safe to repeat.
    pub fn keep<F, Fut>(conn: &gio::DBusConnection, attempt: F) -> Self
    where
        F: Fn(gio::DBusConnection) -> Fut + 'static,
        Fut: Future<Output = bool> + 'static,
    {
        let bus = conn.clone();
        let kept = Self {
            rounds: Rc::default(),
            attempt: Rc::new(move || Box::pin(attempt(bus.clone()))),
        };
        let appeared = kept.clone();
        let vanished = kept.rounds.clone();
        // Not unwatched on drop: it lives as long as the process.
        let _watch = gio::bus_watch_name_on_connection(
            conn,
            NAME,
            gio::BusNameWatcherFlags::NONE,
            move |_, _, _| appeared.again(),
            move |_, _| vanished.set(vanished.get().wrapping_add(1)),
        );
        kept
    }

    /// Register now, as after a change of the chord, and keep trying if KWin does not take it.
    pub fn again(&self) {
        let round = self.rounds.get().wrapping_add(1);
        self.rounds.set(round);
        drive(self.rounds.clone(), round, &PAUSES, self.attempt.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: [Duration; 3] = [Duration::from_millis(1); 3];

    /// An async attempt that fails `failures` times, and how often it was called.
    fn flaky(failures: u32) -> (Rc<Cell<u32>>, Attempt) {
        let calls = Rc::new(Cell::new(0_u32));
        let seen = calls.clone();
        let attempt: Attempt = Rc::new(move || {
            let seen = seen.clone();
            Box::pin(async move {
                seen.set(seen.get().saturating_add(1));
                seen.get() > failures
            })
        });
        (calls, attempt)
    }

    fn run_for(context: &glib::MainContext, millis: u64) {
        let done = Rc::new(Cell::new(false));
        let flag = done.clone();
        glib::timeout_add_local_once(Duration::from_millis(millis), move || flag.set(true));
        while !done.get() {
            context.iteration(true);
        }
    }

    // One test: the timers need the default main context, which one thread holds at a time.
    #[test]
    fn tries_are_bounded_stop_on_success_and_end_with_their_round() {
        let context = glib::MainContext::default();
        let held = context.acquire();
        assert!(held.is_ok());
        for (failures, expected) in [(0, 1), (2, 3), (3, 4), (100, 4)] {
            let (calls, attempt) = flaky(failures);
            drive(Rc::new(Cell::new(1)), 1, &SHORT, attempt);
            run_for(&context, 50);
            assert_eq!(calls.get(), expected, "after {failures} failures");
        }
        // A newer round (a restart of KWin, or its service gone) silences the older one,
        // including while an async attempt is still in flight.
        let calls = Rc::new(Cell::new(0_u32));
        let seen = calls.clone();
        let delayed: Attempt = Rc::new(move || {
            let seen = seen.clone();
            Box::pin(async move {
                seen.set(seen.get().saturating_add(1));
                glib::timeout_future(Duration::from_millis(10)).await;
                false
            })
        });
        let current = Rc::new(Cell::new(1));
        drive(current.clone(), 1, &SHORT, delayed);
        current.set(2);
        run_for(&context, 50);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn the_pauses_grow_and_end() {
        assert!(PAUSES.is_sorted());
        let all: Duration = PAUSES.iter().sum();
        assert!(all >= Duration::from_secs(240) && all <= Duration::from_secs(360));
    }
}
