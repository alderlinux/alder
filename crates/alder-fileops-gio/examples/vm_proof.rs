//! A throwaway driver for exercising `GioDevices` and `GioServers` for real in the development
//! VM (see `docs/evidence/gio-vm`). It reads commands, one per line, from the FIFO named on the
//! command line, runs them on a GLib main loop and prints what it saw to stdout. It is a test
//! tool, not part of Alder: it does nothing a person could not do with the Files app.
//!
//! Commands: `devices`, `mount LABEL`, `eject LABEL`, `connect URI`, `answer ID USER PASSWORD`,
//! `trust ID once|always|no`, `mute`, `cancel ID`, `ls PATH`, `reconnect PLACE`, `disconnect PLACE`, `servers`,
//! `copy SRC DEST PAUSE_AFTER` (pauses after that many effects until the file
//! `/tmp/proof.resume` appears; 0 does not pause), `verify SRC DEST`, `quit`.
//! Events from both adapters are printed as they arrive, with the seconds since start.

use gio::prelude::*;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use alder_fileops::job::{self, JobCommand, JobMachine, JobOp, Request};
use alder_fileops::{
    ConnectId, Credentials, DeviceId, DeviceState, Devices, Feed, Keep, Path, Secret,
    ServerAddress, Servers, Tree, Trust,
};
use alder_fileops_gio::{GioDevices, GioFs, GioServers};

fn path(text: &str) -> Path {
    Path::parse(text).unwrap_or_else(|_| Path::root())
}

struct Proof {
    start: Instant,
    devices: GioDevices,
    servers: GioServers,
    fs: GioFs,
    dev_feed: Feed<alder_fileops::DeviceEvent>,
    srv_feed: Option<Feed<alder_fileops::ServerEvent>>,
}

impl Proof {
    fn say(&self, what: &str) {
        println!("[{:7.2}] {what}", self.start.elapsed().as_secs_f64());
    }

    fn pump(&self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        let ctx = glib::MainContext::default();
        while Instant::now() < until {
            while ctx.iteration(false) {}
            self.events();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn events(&self) {
        for e in self.dev_feed.drain() {
            self.say(&format!("DEVICE EVENT {e:?}"));
        }
        for e in self.srv_feed.iter().flat_map(Feed::drain) {
            self.say(&format!("SERVER EVENT {e:?}"));
        }
    }

    fn device(&self, label: &str) -> Option<(DeviceId, DeviceState)> {
        self.devices
            .devices()
            .ok()?
            .into_iter()
            .find(|d| d.label.as_str() == label)
            .map(|d| (d.id, d.state))
    }

    fn run(&mut self, line: &str) -> bool {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((cmd, args)) = words.split_first() else {
            return true;
        };
        let shown = if *cmd == "answer" {
            "(credentials)".to_owned()
        } else {
            args.join(" ")
        };
        self.say(&format!("> {cmd} {shown}"));
        match (*cmd, args) {
            ("quit", _) => return false,
            ("devices", _) => match self.devices.devices() {
                Ok(all) => {
                    for d in all {
                        self.say(&format!("  {d:?}"));
                    }
                }
                Err(e) => self.say(&format!("  error {e:?}")),
            },
            ("mount", [label]) => match self.device(label) {
                Some((id, _)) => {
                    let started = Instant::now();
                    let r = self.devices.mount(id);
                    self.say(&format!("  mount -> {r:?} in {:?}", started.elapsed()));
                    self.say(&format!("  now {:?}", self.device(label)));
                }
                None => self.say("  no such device"),
            },
            ("eject", [label]) => match self.device(label) {
                Some((id, _)) => {
                    let started = Instant::now();
                    let r = Devices::eject(&mut self.devices, id);
                    self.say(&format!("  eject -> {r:?} in {:?}", started.elapsed()));
                    self.pump(500);
                    self.say(&format!("  now {:?}", self.device(label)));
                }
                None => self.say("  no such device"),
            },
            ("connect", [uri]) => match ServerAddress::parse(uri) {
                Ok(a) => {
                    let r = self.servers.connect(&a, false);
                    self.say(&format!("  connect -> {r:?}"));
                }
                Err(e) => self.say(&format!("  bad address {e:?}")),
            },
            ("answer", [id, user, pw]) => {
                let id = ConnectId::new(id.parse().unwrap_or(0));
                let c = Credentials {
                    user: (*user).to_owned(),
                    domain: None,
                    password: Secret::new(pw),
                };
                let r = self.servers.answer(id, c, Keep::Never);
                self.say(&format!("  answer -> {r:?}"));
            }
            ("trust", [id, how]) => {
                let id = ConnectId::new(id.parse().unwrap_or(0));
                let answer = match *how {
                    "once" => Trust::Once,
                    "always" => Trust::Always,
                    _ => Trust::No,
                };
                let r = self.servers.trust(id, answer);
                self.say(&format!("  trust {answer:?} -> {r:?}"));
            }
            // Nobody is subscribed any more: the defaults answer GVfs's questions.
            ("mute", _) => {
                self.srv_feed = None;
                self.say("  server events muted (no subscriber)");
            }
            ("cancel", [id]) => {
                let r = self.servers.cancel(ConnectId::new(id.parse().unwrap_or(0)));
                self.say(&format!("  cancel -> {r:?}"));
            }
            ("servers", _) => self.say(&format!("  {:?}", self.servers.servers())),
            ("ls", [p]) => match self.fs.list(&path(p)) {
                Ok(v) => self.say(&format!(
                    "  {} entries: {}",
                    v.len(),
                    v.iter()
                        .take(12)
                        .map(|e| e.name.to_string())
                        .collect::<Vec<_>>()
                        .join(" ")
                )),
                Err(e) => self.say(&format!("  error {e:?}")),
            },
            ("reconnect", [p]) => {
                let r = self.servers.reconnect(&path(p));
                self.say(&format!("  reconnect -> {r:?}"));
            }
            ("disconnect", [p]) => {
                let r = self.servers.disconnect(&path(p));
                self.say(&format!("  disconnect -> {r:?}"));
            }
            ("copy", [src, dest, pause]) => self.copy(src, dest, pause.parse().unwrap_or(0)),
            ("verify", [src, dest]) => self.verify(src, dest),
            _ => self.say("  unknown command"),
        }
        self.events();
        true
    }

    /// The job machine, driven one effect at a time so the pull can land between two of them.
    fn copy(&mut self, src: &str, dest: &str, pause_after: usize) {
        let req = Request {
            op: JobOp::Copy,
            sources: vec![path(src)],
            destination: path(dest),
        };
        let prepared = match job::prepare(&self.fs, &req) {
            Ok(p) => p,
            Err(e) => return self.say(&format!("  prepare failed {e:?}")),
        };
        let total = prepared.entries();
        let mut machine = match JobMachine::start(prepared, job::Policy::default()) {
            Ok(m) => m,
            Err(e) => return self.say(&format!("  refused {e:?}")),
        };
        let mut event = job::Event::Pump;
        let mut effects = 0usize;
        let mut errors = Vec::new();
        let mut lost = false;
        let mut idle = 0;
        let mut streak = job::Streak::default();
        for _ in 0..(total * 12 + 16) {
            let (next, command) = job::step(machine, event);
            machine = next;
            if matches!(command, JobCommand::Finished) {
                break;
            }
            event = match job::execute(&mut self.fs, &command) {
                Some(done) => {
                    idle = 0;
                    effects += 1;
                    let mut ev = done.event;
                    let streak_says = streak.saw(done.error.as_ref().map(|e| &e.1));
                    if let Some((entry, error)) = done.error {
                        if !lost && (streak_says || machine.place_gone(&self.fs, entry, &error)) {
                            lost = true;
                            ev = job::Event::Lost(entry);
                            self.say(&format!("  PLACE GONE at {entry:?}: {error:?}"));
                        }
                        errors.push(error);
                    }
                    if pause_after != 0 && effects == pause_after {
                        self.say(&format!("PAUSED after {effects} effects"));
                        while !std::path::Path::new("/tmp/proof.resume").exists() {
                            self.pump(100);
                        }
                        self.say("RESUMED");
                    }
                    ev
                }
                None => {
                    idle += 1;
                    if idle > 2 {
                        break;
                    }
                    job::Event::Pump
                }
            };
        }
        self.say(&format!(
            "  copy finished: {effects} effects, {} errors, progress {:?}",
            errors.len(),
            machine.progress()
        ));
        for e in errors.iter().take(3) {
            self.say(&format!("  error: {e:?}"));
        }
    }

    /// Every file under `dest` is byte-equal to its counterpart under `src` (no partial file);
    /// every file under `src` is still there.
    fn verify(&self, src: &str, dest: &str) {
        let (mut whole, mut bad) = (0, 0);
        let src_dir = PathBuf::from(src);
        let dest_dir = PathBuf::from(dest);
        for entry in walk(&dest_dir) {
            let rel = entry.strip_prefix(&dest_dir).unwrap_or(&entry);
            match (std::fs::read(&entry), std::fs::read(src_dir.join(rel))) {
                (Ok(a), Ok(b)) if a == b => whole += 1,
                _ => bad += 1,
            }
        }
        self.say(&format!(
            "  VERIFY dest files whole={whole} partial_or_wrong={bad}; source files in place={}",
            walk(&src_dir).len()
        ));
    }
}

fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn main() {
    let Some(fifo) = std::env::args().nth(1) else {
        println!("usage: vm_proof FIFO");
        return;
    };
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        // Reopened after each writer closes, so `echo cmd > fifo` works any number of times.
        loop {
            if let Ok(f) = std::fs::File::open(&fifo) {
                for line in BufReader::new(f).lines().map_while(Result::ok) {
                    if tx.send(line).is_err() {
                        return;
                    }
                }
            }
        }
    });
    let fs = GioFs::new();
    let mut devices = GioDevices::new();
    let state = std::env::temp_dir().join("vm-proof-servers.state");
    let mut servers = GioServers::new(fs.lost_places(), state);
    let (Ok(dev_feed), Ok(srv_feed)) = (devices.subscribe(), servers.subscribe()) else {
        println!("cannot subscribe");
        return;
    };
    let mut proof = Proof {
        start: Instant::now(),
        devices,
        servers,
        fs,
        dev_feed,
        srv_feed: Some(srv_feed),
    };
    // The raw signals, to tell an adapter fault from a delivery one.
    let monitor = gio::VolumeMonitor::get();
    monitor.connect_volume_added(|_, v| println!("RAW volume-added {}", v.name()));
    monitor.connect_volume_removed(|_, v| println!("RAW volume-removed {}", v.name()));
    monitor.connect_mount_added(|_, m| println!("RAW mount-added {}", m.name()));
    monitor.connect_mount_removed(|_, m| println!("RAW mount-removed {}", m.name()));
    proof.say("READY");
    loop {
        proof.pump(50);
        while let Ok(line) = rx.try_recv() {
            if !proof.run(&line) {
                proof.say("BYE");
                return;
            }
        }
    }
}
