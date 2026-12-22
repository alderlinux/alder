//! The model's display ports on the machine: KScreen through `alder-system`, the guard's files
//! and units (the order is the model's, `displays::guard`), and PowerDevil's brightness.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use alder_settings_model::displays::guard::Guarded;
use alder_settings_model::displays::{Arrangement, Connector, Mode, ModeId, Output, Setting};
use alder_system::displays as kscreen;
use libadwaita::gio::prelude::*;
use libadwaita::{gio, glib};

/// The unit that applies what is to be tried and puts the old arrangement back when it ends.
const TRY: &str = "alder-display-try.service";
/// The unit that puts back what was left waiting.
const BACK: &str = "alder-display-revert.service";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
/// How long KScreen has to show what it was asked for.
const APPLY: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(250);

const REFUSED: &str = "The display did not accept that.";

fn output(screen: kscreen::Screen) -> Output {
    Output {
        built_in: screen.built_in,
        preferred: screen.preferred.map(ModeId),
        modes: screen
            .modes
            .into_iter()
            .map(|m| Mode {
                id: ModeId(m.name),
                width: m.width,
                height: m.height,
                millihertz: m.millihertz,
            })
            .collect(),
        setting: Setting {
            connector: Connector(screen.name),
            enabled: screen.enabled,
            mode: ModeId(screen.mode),
            scale: screen.scale,
            x: screen.x,
            y: screen.y,
            priority: screen.priority,
            mirrors: screen.mirrors.map(Connector),
        },
    }
}

/// The connected displays now; `None` when KScreen does not answer.
pub fn read() -> Option<Vec<Output>> {
    Some(kscreen::read()?.into_iter().map(output).collect())
}

/// An arrangement as `kscreen-doctor`'s arguments, one display to a line.
pub fn lines(arrangement: &Arrangement) -> String {
    arrangement
        .iter()
        .map(|s| {
            let output = format!("output.{}", s.connector.0);
            if !s.enabled {
                return format!("{output}.disable\n");
            }
            let mirrored = s.mirrors.as_ref().map_or("none", |c| c.0.as_str());
            format!(
                "{output}.enable {output}.mode.{} {output}.scale.{}.{:03} \
                 {output}.position.{},{} {output}.priority.{} {output}.mirror.{mirrored}\n",
                s.mode.0,
                s.scale / 1000,
                s.scale % 1000,
                s.x,
                s.y,
                s.priority,
            )
        })
        .collect()
}

/// Whether `now` is what was asked for. KWin may move a display to close a gap, and rounds a
/// scale to what it can draw, so neither has to be exact.
fn in_force(now: &[Output], asked: &Arrangement) -> bool {
    asked.iter().all(|want| {
        now.iter()
            .map(|o| &o.setting)
            .find(|s| s.connector == want.connector)
            .is_some_and(|s| {
                s.enabled == want.enabled
                    && (!want.enabled
                        || (s.mode == want.mode
                            && s.scale.abs_diff(want.scale) <= 10
                            && s.priority == want.priority
                            && s.mirrors == want.mirrors))
            })
    })
}

/// The guard's files and units, and the session bus they are spoken to over.
#[derive(Clone)]
pub struct Machine {
    bus: gio::DBusConnection,
    state: PathBuf,
}

impl Machine {
    pub fn connect() -> Option<Self> {
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
        Some(Self {
            bus,
            state: state_home().join("alder"),
        })
    }

    fn previous(&self) -> PathBuf {
        self.state.join("display-previous")
    }

    fn next(&self) -> PathBuf {
        self.state.join("display-next")
    }

    fn unit(&self, method: &str, unit: &str) -> Result<(), glib::Error> {
        self.bus
            .call_sync(
                Some(SYSTEMD),
                "/org/freedesktop/systemd1",
                MANAGER,
                method,
                Some(&(unit, "replace").to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                5000,
                gio::Cancellable::NONE,
            )
            .map(|_| ())
    }

    /// Puts back what a change left waiting: Settings went away while it asked.
    pub fn recover(&self) {
        if self.previous().exists()
            && let Err(error) = self.unit("StartUnit", BACK)
        {
            tracing::warn!(%error, "cannot put the displays back");
        }
    }

    pub fn brightness(&self) -> Option<u8> {
        alder_system::brightness::read(&self.bus)
    }

    pub fn set_brightness(&self, percent: u8) {
        alder_system::brightness::set(&self.bus, percent);
    }
}

/// Where state lives: what `%S` is in the units.
fn state_home() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
}

fn written(path: &PathBuf, contents: &str) -> std::io::Result<()> {
    let part = path.with_extension("part");
    std::fs::write(&part, contents)?;
    std::fs::rename(part, path)
}

impl Guarded for Machine {
    fn held(&mut self) -> bool {
        self.previous().exists()
    }

    fn hold(&mut self, previous: &Arrangement, next: &Arrangement) -> Result<(), String> {
        // The file that marks a change as waiting is written last.
        std::fs::create_dir_all(&self.state)
            .and_then(|()| written(&self.next(), &lines(next)))
            .and_then(|()| written(&self.previous(), &lines(previous)))
            .map_err(|error| {
                tracing::warn!(%error, "cannot write down the arrangement to go back to");
                "The old arrangement could not be saved, so nothing was changed.".to_owned()
            })
    }

    fn start(&mut self) -> Result<(), String> {
        self.unit("StartUnit", TRY).map_err(|error| {
            tracing::warn!(%error, "cannot start the guard");
            "The change could not be guarded, so nothing was changed.".to_owned()
        })
    }

    fn applied(&mut self, next: &Arrangement) -> Result<(), String> {
        let until = Instant::now();
        while until.elapsed() < APPLY {
            if read().is_some_and(|now| in_force(&now, next)) {
                return Ok(());
            }
            std::thread::sleep(POLL);
        }
        Err(REFUSED.to_owned())
    }

    fn release(&mut self) {
        for path in [self.previous(), self.next()] {
            if let Err(error) = std::fs::remove_file(&path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(%error, "cannot forget the old arrangement");
            }
        }
    }

    fn stop(&mut self) {
        if let Err(error) = self.unit("StopUnit", TRY) {
            tracing::debug!(%error, "the guard was not running");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arrangement_is_one_line_of_arguments_a_display() {
        let setting = |name: &str, enabled, mirrors: Option<&str>| Setting {
            connector: Connector(name.to_owned()),
            enabled,
            mode: ModeId("1920x1200@60".to_owned()),
            scale: 1250,
            x: 1536,
            y: 0,
            priority: 1,
            mirrors: mirrors.map(|m| Connector(m.to_owned())),
        };
        assert_eq!(
            lines(&vec![
                setting("eDP-1", true, None),
                setting("DP-1", false, None)
            ]),
            "output.eDP-1.enable output.eDP-1.mode.1920x1200@60 output.eDP-1.scale.1.250 \
             output.eDP-1.position.1536,0 output.eDP-1.priority.1 output.eDP-1.mirror.none\n\
             output.DP-1.disable\n"
        );
    }
}
