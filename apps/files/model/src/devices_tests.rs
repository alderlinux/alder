//! The rows and the window over `MemFs` scripts: plug in, mount, copy, eject refused, eject, pull
//! out, and pull out in the middle of a copy (#790).
use alder_fileops::job::{JobOp, Request};
use alder_fileops::{
    DeviceAccess, DeviceEvent, DeviceId, DeviceKind, DeviceSpec, Devices, Feed, FileSpec, FsError,
    MemFs, Size, Tree, VolumeSpec, Volumes,
};
use alder_view::{Row, Tone, Trailing};
use proptest::prelude::*;

use crate::jobs::{Jobs, Pumped};
use crate::{Command, Event, Path, Places, State, WindowView, fixtures, step, view};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const HOME: &str = "/home/rowan";

struct Window {
    state: State,
    fs: MemFs,
    feed: Feed<DeviceEvent>,
}

impl Window {
    fn new() -> TestResult<Self> {
        let mut fs = MemFs::build()
            .volume("/", VolumeSpec::new("This laptop", Size::new(1_000_000)))
            .folder(HOME)
            .finish()?;
        let feed = fs.subscribe()?;
        let places = Places {
            home: Some(Path::parse(HOME)?),
            volumes: fs.volumes()?,
            devices: fs.devices()?,
            ..Places::default()
        };
        let state = step(State::default(), Event::PlacesChanged(places)).0;
        let mut window = Self { state, fs, feed };
        window.send(Event::GoTo(Path::parse(HOME)?))?;
        Ok(window)
    }

    /// One event, with the listing it asks for answered from the files.
    fn send(&mut self, event: Event) -> TestResult<Command> {
        let (state, command) = step(std::mem::take(&mut self.state), event);
        self.state = state;
        if let Command::List(id, path) = &command {
            let result = fixtures::listing(&self.fs, path);
            self.state = step(std::mem::take(&mut self.state), Event::Listed(*id, result)).0;
        }
        Ok(command)
    }

    /// What the port announced since last time.
    fn pump(&mut self) -> TestResult {
        for event in self.feed.drain() {
            self.send(Event::Device(event))?;
        }
        Ok(())
    }

    fn click(&mut self, id: DeviceId) -> TestResult {
        if let Command::Mount(id) = self.send(Event::DeviceClicked(id))?
            && let Err(error) = self.fs.mount(id)
        {
            self.send(Event::MountFailed(id, error))?;
        }
        self.pump()
    }

    fn row(&self, id: DeviceId) -> TestResult<Option<Row>> {
        let WindowView::Browser(view) = view(&self.state)? else {
            return Err("no window".into());
        };
        let wanted = format!("device-{}", id.get());
        Ok(view
            .sidebar
            .sections()
            .iter()
            .flat_map(|s| &s.rows)
            .find(|r| r.id.as_str() == wanted)
            .cloned())
    }

    fn said(&mut self) -> Option<(String, Tone)> {
        self.state.take_notice().map(|n| (n.text, n.tone))
    }

    fn at(&self) -> String {
        self.state
            .current()
            .map(ToString::to_string)
            .unwrap_or_default()
    }
}

fn stick() -> DeviceSpec {
    DeviceSpec::new("STICK", DeviceKind::Drive, Size::new(10_000))
        .file("a.txt", FileSpec::text("alpha"))
}

#[test]
fn plug_in_mount_eject_and_pull_out() -> TestResult {
    let mut w = Window::new()?;
    let id = w.fs.plug_in(stick())?;
    let phone = w.fs.plug_in(DeviceSpec::phone("Phone"))?;
    w.pump()?;
    let row = w.row(id)?.ok_or("no row")?;
    assert_eq!((row.enabled, row.trailing), (true, Trailing::None));
    assert!(w.row(phone)?.is_none(), "phones have their own issue");

    w.click(id)?;
    assert_eq!(w.at(), "/run/media/me/STICK", "opened once mounted");
    assert!(
        matches!(w.row(id)?.ok_or("no row")?.trailing, Trailing::Action(a)
        if a.id.as_str() == format!("eject-device-{}", id.get()))
    );

    w.fs.set_busy(id, true)?;
    assert_eq!(Devices::eject(&mut w.fs, id), Err(FsError::DeviceBusy(id)));
    w.fs.set_busy(id, false)?;
    Devices::eject(&mut w.fs, id)?;
    let label = alder_fileops::Name::new("STICK")?;
    w.send(Event::Ejected(label))?;
    assert_eq!(w.said(), Some(("STICK can be removed".into(), Tone::Ok)));
    w.pump()?;
    assert_eq!(w.at(), HOME);
    assert_eq!(w.said(), None, "moving Home after an eject is not news");
    let row = w.row(id)?.ok_or("the row stays")?;
    assert!(!row.enabled, "dimmed until pulled out");
    assert_eq!(w.send(Event::DeviceClicked(id))?, Command::None);

    w.fs.pull_out(id)?;
    w.pump()?;
    assert!(w.row(id)?.is_none());
    assert_eq!(w.said(), None);
    Ok(())
}

#[test]
fn a_drive_pulled_out_moves_the_window_home_and_closes_its_tabs_once() -> TestResult {
    let mut w = Window::new()?;
    let id = w.fs.plug_in(stick().mounted())?;
    w.pump()?;
    let mount = Path::parse("/run/media/me/STICK")?;
    w.send(Event::NewTab(mount.clone()))?;
    w.send(Event::NewTab(mount.clone()))?;
    w.fs.pull_out(id)?;
    w.pump()?;
    assert_eq!(w.at(), HOME);
    let WindowView::Browser(shown) = view(&w.state)? else {
        return Err("no window".into());
    };
    assert_eq!(shown.tabs.len(), 2, "the parked tab on the drive closed");
    assert!(shown.tabs.iter().all(|t| !t.path.starts_with(&mount)));
    assert!(!shown.can_go_back || w.state.current() != Some(&mount));
    let (text, tone) = w.said().ok_or("said nothing")?;
    assert_eq!(tone, Tone::Warn);
    assert!(
        text.contains("STICK was removed") && !text.contains("safe"),
        "{text}"
    );
    assert_eq!(w.said(), None);
    Ok(())
}

#[test]
fn a_failed_mount_says_why_and_leaves_the_row_as_it_was() -> TestResult {
    let mut w = Window::new()?;
    let id = w.fs.plug_in(stick().encrypted())?;
    w.pump()?;
    w.click(id)?;
    assert_eq!(w.at(), HOME);
    let (text, tone) = w.said().ok_or("said nothing")?;
    assert_eq!(tone, Tone::Danger);
    assert!(text.contains("encrypted"), "{text}");
    assert!(matches!(
        w.row(id)?.ok_or("no row")?.trailing,
        Trailing::None
    ));
    Ok(())
}

#[test]
fn going_elsewhere_gives_up_on_opening_a_drive() -> TestResult {
    let mut w = Window::new()?;
    let id = w.fs.plug_in(stick())?;
    w.pump()?;
    assert_eq!(w.send(Event::DeviceClicked(id))?, Command::Mount(id));
    w.send(Event::Up)?;
    w.fs.mount(id)?;
    w.pump()?;
    assert_eq!(w.at(), "/home");
    Ok(())
}

#[test]
fn a_read_only_drive_has_the_lock_and_takes_nothing() -> TestResult {
    let mut w = Window::new()?;
    let id = w.fs.plug_in(stick().access(DeviceAccess::ReadOnly))?;
    w.pump()?;
    w.click(id)?;
    let row = w.row(id)?.ok_or("no row")?;
    assert!(matches!(row.lead, alder_view::Lead::Icon(i) if i.as_str() == "changes-prevent"));
    assert!(!w.state.can_make_here());
    let inside = Path::parse("/run/media/me/STICK/x")?;
    assert!(crate::devices::refusal(&w.fs.devices()?, &inside).is_some());
    assert!(crate::devices::refusal(&w.fs.devices()?, &Path::parse(HOME)?).is_none());
    Ok(())
}

#[test]
fn a_drive_pulled_out_mid_copy_leaves_an_account_and_only_whole_files() -> TestResult {
    let mut w = Window::new()?;
    let mut spec = DeviceSpec::new("STICK", DeviceKind::Drive, Size::new(10_000));
    for n in 1..=6 {
        spec = spec.file(&format!("f{n}"), FileSpec::text("data"));
    }
    let id = w.fs.plug_in(spec.mounted())?;
    let mount = Path::parse("/run/media/me/STICK")?;
    let dest = Path::parse(HOME)?;
    let request = Request {
        op: JobOp::Copy,
        sources: (1..=6)
            .map(|n| Path::parse(&format!("{mount}/f{n}")))
            .collect::<Result<_, _>>()?,
        destination: dest.clone(),
    };
    let mut jobs = Jobs::default();
    let (mut job, link) = jobs
        .begin(&w.fs, &request, Default::default())
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        jobs.writing_below(&dest).map(|(_, name)| name),
        Some("Copying to rowan".into())
    );
    assert_eq!(
        jobs.writing_below(&mount),
        None,
        "a copy only reads its source"
    );
    while job.snapshot().progress.is_none_or(|p| p.done < 2) {
        assert_eq!(job.pump(&mut w.fs, Default::default()), Pumped::Go);
    }
    w.fs.pull_out(id)?;
    while job.pump(&mut w.fs, Default::default()) == Pumped::Go {}
    link.publish(&job);
    let settled = jobs.poll(Default::default());
    // What is really there is what is counted.
    let arrived = w.fs.list(&dest)?;
    let n = arrived.len();
    assert!((2..6).contains(&n), "{n}");
    assert!(
        arrived.iter().all(|e| e.size == Size::new(4)),
        "no half-written file"
    );
    let toast = settled
        .first()
        .and_then(|s| s.failure.clone())
        .ok_or("no failure")?;
    assert!(
        toast.contains(&format!("{n} files arrived whole")),
        "{toast}"
    );
    assert!(!toast.contains("safe") && !toast.contains("“"), "{toast}");
    let shown = jobs.view(Default::default(), alder_domain::UtcOffset::UTC)?;
    let lost = shown.lost.first().ok_or("nothing kept in the popover")?;
    assert_eq!(
        lost.detail.as_str(),
        format!(
            "{n} files arrived whole. “f{}” was the first that did not.",
            n + 1
        )
    );
    assert!(shown.ring.is_some());
    jobs.dismiss(lost.id);
    assert!(
        jobs.view(Default::default(), alder_domain::UtcOffset::UTC)?
            .lost
            .is_empty()
    );
    Ok(())
}

proptest! {
    /// Whatever the drive does, the window never stays on a drive that has gone, never says
    /// "can be removed" of its own accord, and each row's button matches its state.
    #[test]
    fn any_script_keeps_the_window_off_gone_drives(script in proptest::collection::vec(0u8..6, 0..40)) {
        let run = || -> TestResult {
            let mut w = Window::new()?;
            let mut id = None;
            for op in script {
                match (op, id) {
                    (0, None) => id = Some(w.fs.plug_in(stick())?),
                    (1, Some(id)) => w.click(id)?,
                    (2, Some(id)) => {
                        let _ = Devices::eject(&mut w.fs, id);
                    }
                    (3, Some(at)) => {
                        w.fs.pull_out(at)?;
                        id = None;
                    }
                    (4, _) => { w.send(Event::Back)?; }
                    (5, _) => { w.send(Event::NewTab(Path::parse(HOME)?))?; }
                    _ => {}
                }
                w.pump()?;
                let devices = w.fs.devices()?;
                if let Some(here) = w.state.current()
                    && here.to_string().starts_with("/run/media/me/")
                {
                    prop_mounted(&devices, here)?;
                }
                if let Some((text, _)) = w.said() {
                    assert!(!text.contains("can be removed"), "{text}");
                }
                for device in &devices {
                    let row = w.row(device.id)?.ok_or("a listed drive has no row")?;
                    let mounted = matches!(device.state, alder_fileops::DeviceState::Mounted { .. });
                    assert_eq!(matches!(row.trailing, Trailing::Action(_)), mounted);
                }
            }
            Ok(())
        };
        run().map_err(|e| TestCaseError::fail(e.to_string()))?;
    }
}

fn prop_mounted(devices: &[alder_fileops::Device], here: &Path) -> TestResult {
    let on_one = devices.iter().any(|d| {
        matches!(&d.state, alder_fileops::DeviceState::Mounted { mount, .. } if here.starts_with(mount))
    });
    if on_one {
        Ok(())
    } else {
        Err(format!("showing {here}, which is gone").into())
    }
}
