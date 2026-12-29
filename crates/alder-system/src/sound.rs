//! What Settings' Sound page reads and changes beyond the volume quick settings has: every
//! output and microphone, each app's stream, the two channels of an output, the microphone's
//! level and a test tone. Edge code over PipeWire's PulseAudio server (`pactl`, `parec`,
//! `pacat`).
//!
//! Reads batch `pactl --format=json info` and `pactl --format=json list` in parallel (instead of
//! four sequential subprocesses) and share a cache refreshed off the main thread by
//! [`subscribe`]. Volume/mute/balance mutations are queued to a coalescing background worker so
//! dragging a slider never blocks the GTK main thread.

use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::TAU;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use alder_shell_model::quick::Volume;
use serde_json::Value;

/// The name the test tone plays under, so that it is not listed as an app.
const TONE_CLIENT: &str = "alder-test-tone";

/// An output or a microphone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    /// The server's name for it, stable across restarts.
    pub name: String,
    /// The PipeWire id `wpctl` takes.
    pub object_id: Option<u32>,
    pub description: String,
    /// `pci`, `usb`, `bluetooth` and so on; empty when unsaid.
    pub bus: String,
    /// `device.form_factor`: `headset`, `headphone`, `speaker` and so on.
    pub form_factor: String,
    /// The active port's type (`Speaker`, `HDMI`, `Mic`); empty without ports.
    pub port_type: String,
    /// The Bluetooth profile in use.
    pub profile: String,
    /// The loudest channel, in percent as `wpctl` counts it.
    pub percent: u8,
    pub muted: bool,
    /// Front left and front right, when it has both.
    pub sides: Option<(u8, u8)>,
}

/// One stream of sound being played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    pub id: u32,
    pub app: String,
    pub icon: Option<String>,
    /// An event sound and not an app's own.
    pub event: bool,
    pub percent: u8,
    pub muted: bool,
}

/// Everything the server says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Server {
    pub sinks: Vec<Node>,
    /// Microphones only: a sink's monitor is not one.
    pub sources: Vec<Node>,
    pub default_sink: Option<String>,
    pub default_source: Option<String>,
    pub playing: Vec<Playing>,
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn prop<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get("properties").map_or("", |p| text(p, key))
}

fn percent_of(channel: &Value) -> Option<u8> {
    let n: u32 = text(channel, "value_percent")
        .trim()
        .trim_end_matches('%')
        .parse()
        .ok()?;
    u8::try_from(n.min(100)).ok()
}

fn loudest(value: &Value) -> u8 {
    value
        .get("volume")
        .and_then(Value::as_object)
        .and_then(|channels| channels.values().filter_map(percent_of).max())
        .unwrap_or(0)
}

fn node(value: &Value) -> Option<Node> {
    let name = text(value, "name");
    // PipeWire's stand-in when there is no sound card is no output.
    if name.is_empty() || name == "auto_null" {
        return None;
    }
    let active = text(value, "active_port");
    let port_type = value
        .get("ports")
        .and_then(Value::as_array)
        .and_then(|ports| ports.iter().find(|p| text(p, "name") == active))
        .map_or("", |port| text(port, "type"));
    let side = |key: &str| value.get("volume")?.get(key).and_then(percent_of);
    let api = prop(value, "device.api");
    let bus = if api.starts_with("bluez") {
        "bluetooth"
    } else {
        prop(value, "device.bus")
    };
    let object_id = prop(value, "object.id").parse::<u32>().ok().or_else(|| {
        value
            .get("index")
            .and_then(Value::as_u64)
            .and_then(|i| u32::try_from(i).ok())
    });
    Some(Node {
        name: name.to_owned(),
        object_id,
        description: text(value, "description").to_owned(),
        bus: bus.to_owned(),
        form_factor: prop(value, "device.form_factor").to_owned(),
        port_type: port_type.to_owned(),
        profile: prop(value, "api.bluez5.profile").to_owned(),
        percent: loudest(value),
        muted: value.get("mute").and_then(Value::as_bool).unwrap_or(false),
        sides: side("front-left").zip(side("front-right")),
    })
}

fn playing(value: &Value) -> Option<Playing> {
    let id = u32::try_from(value.get("index")?.as_u64()?).ok()?;
    let corked = value
        .get("corked")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let first = |keys: &[&str]| {
        keys.iter()
            .map(|key| prop(value, key))
            .find(|v| !v.is_empty())
            .map(str::to_owned)
    };
    let client = first(&[
        "application.name",
        "application.process.binary",
        "node.name",
    ]);
    if corked || client.as_deref() == Some(TONE_CLIENT) {
        return None;
    }
    let event = prop(value, "media.role") == "event";
    Some(Playing {
        id,
        app: client.unwrap_or_else(|| "An app".to_owned()),
        icon: first(&["application.icon_name", "application.process.binary"]),
        event,
        percent: loudest(value),
        muted: value.get("mute").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn items_from_array<T>(values: Option<&Vec<Value>>, item: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    values
        .map(|arr| arr.iter().filter_map(item).collect())
        .unwrap_or_default()
}

fn list<T>(json: &str, item: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    let parsed = serde_json::from_str::<Value>(json).ok();
    items_from_array(parsed.as_ref().and_then(Value::as_array), item)
}

fn source_node(v: &Value) -> Option<Node> {
    let monitor = text(v, "name").ends_with(".monitor") || prop(v, "device.class") == "monitor";
    if monitor { None } else { node(v) }
}

fn finish_server(
    info: &Value,
    sinks: Vec<Node>,
    sources: Vec<Node>,
    playing: Vec<Playing>,
) -> Server {
    let default = |key: &str, nodes: &[Node]| {
        let name = text(info, key);
        nodes
            .iter()
            .any(|n| n.name == name)
            .then(|| name.to_owned())
    };
    Server {
        default_sink: default("default_sink_name", &sinks),
        default_source: default("default_source_name", &sources),
        sinks,
        sources,
        playing,
    }
}

/// The server's account from `pactl --format=json`: `info`, `list sinks`, `list sources` and
/// `list sink-inputs`. Text that does not read is nothing there, never a wrong device.
pub fn parse(info: &str, sinks: &str, sources: &str, inputs: &str) -> Server {
    let info: Value = serde_json::from_str(info).unwrap_or_default();
    let sinks = list(sinks, node);
    let sources = list(sources, source_node);
    let playing = list(inputs, playing);
    finish_server(&info, sinks, sources, playing)
}

/// The server's account from a single `pactl --format=json list` object together with
/// `pactl --format=json info`. Returns `None` if `list_json` is not a JSON object.
pub fn parse_list(info: &str, list_json: &str) -> Option<Server> {
    let obj = serde_json::from_str::<Value>(list_json).ok()?;
    let map = obj.as_object()?;
    let info: Value = serde_json::from_str(info).unwrap_or_default();
    let sinks = items_from_array(map.get("sinks").and_then(Value::as_array), node);
    let sources = items_from_array(map.get("sources").and_then(Value::as_array), source_node);
    let raw_inputs = map
        .get("sink_inputs")
        .or_else(|| map.get("sink-inputs"))
        .and_then(Value::as_array);
    let playing = items_from_array(raw_inputs, playing);
    Some(finish_server(&info, sinks, sources, playing))
}

/// Converts a parsed [`Server`] into the quick-settings [`Sink`](crate::Sink) list.
pub(crate) fn sinks_from_server(server: &Server) -> Vec<crate::Sink> {
    server
        .sinks
        .iter()
        .filter_map(|n| {
            let id = n.object_id?;
            let label = if n.description.is_empty() {
                &n.name
            } else {
                &n.description
            };
            if label.is_empty() {
                return None;
            }
            Some(crate::Sink {
                id,
                name: label.to_owned(),
                default: server.default_sink.as_deref() == Some(n.name.as_str()),
            })
        })
        .collect()
}

/// Scales a stereo `(left, right)` channel pair to a new master `target` volume (`0..=100`),
/// preserving the louder-to-weaker channel ratio (#1406).
///
/// When `left == right` (including `(0, 0)`), both channels receive `target`. Otherwise the louder
/// channel is set to `target` and the weaker channel is scaled proportionally with nearest-integer
/// rounding.
pub fn scale_sides((left, right): (u8, u8), target: u8) -> (u8, u8) {
    let target = target.min(100);
    let loud = u32::from(left.max(right));
    if loud == 0 || left == right {
        return (target, target);
    }
    let scale = |ch: u8| {
        let scaled = u32::from(target)
            .saturating_mul(u32::from(ch))
            .saturating_add(loud / 2)
            .checked_div(loud)
            .unwrap_or(0);
        u8::try_from(scaled.min(100)).unwrap_or(100)
    };
    if left > right {
        (target, scale(right))
    } else {
        (scale(left), target)
    }
}

/// How a master volume change should be applied to the default sink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VolumeTarget {
    /// Balanced or mono output: set every channel to one percentage.
    Scalar(u8),
    /// Stereo output with an uneven L/R balance: set left and right explicitly on `sink`.
    Stereo { sink: String, left: u8, right: u8 },
}

/// Decides whether changing the default sink's master volume to `percent` should set a scalar or
/// explicit `(left, right)` levels so a user's L/R balance is preserved (#1406). Updates
/// `remembered_balance` so dragging through `0%` and back up keeps the previous balance.
pub(crate) fn plan_default_volume(
    server: &Server,
    percent: u8,
    remembered_balance: &mut Option<(String, (u8, u8))>,
) -> VolumeTarget {
    let target = percent.min(100);
    let sink = server
        .default_sink
        .as_deref()
        .and_then(|name| server.sinks.iter().find(|n| n.name == name))
        .or_else(|| server.sinks.first());
    let Some(sink) = sink else {
        return VolumeTarget::Scalar(target);
    };
    let Some((left, right)) = sink.sides else {
        return VolumeTarget::Scalar(target);
    };
    let reference = if left != right {
        *remembered_balance = Some((sink.name.clone(), (left, right)));
        Some((left, right))
    } else if left > 0 {
        if remembered_balance
            .as_ref()
            .is_some_and(|(name, _)| name == &sink.name)
        {
            *remembered_balance = None;
        }
        None
    } else {
        remembered_balance
            .as_ref()
            .filter(|(name, _)| name == &sink.name)
            .map(|(_, pair)| *pair)
    };
    match reference {
        Some(pair) => {
            let (new_left, new_right) = scale_sides(pair, target);
            VolumeTarget::Stereo {
                sink: sink.name.clone(),
                left: new_left,
                right: new_right,
            }
        }
        None => VolumeTarget::Scalar(target),
    }
}

/// Extracts the default output's [`Volume`] from a parsed [`Server`].
pub(crate) fn volume_from_server(server: &Server) -> Option<Volume> {
    let sink = server
        .default_sink
        .as_deref()
        .and_then(|name| server.sinks.iter().find(|n| n.name == name))
        .or_else(|| server.sinks.first())?;
    Some(Volume {
        percent: sink.percent.min(100),
        muted: sink.muted,
    })
}

fn spawn_pactl(args: &[&str]) -> Option<Child> {
    Command::new("pactl")
        // Its JSON writes decimals in the locale's way otherwise.
        .env("LC_NUMERIC", "C")
        .arg("--format=json")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

fn wait_stdout(child: Option<Child>) -> String {
    child
        .and_then(|c| c.wait_with_output().ok())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// Fetches the server's full state using two parallel `pactl --format=json` calls (`info` +
/// `list`) instead of four sequential subprocesses. Falls back to parallel individual `list`
/// queries if `pactl --format=json list` is not supported.
fn read_uncached() -> Server {
    let info_child = spawn_pactl(&["info"]);
    let list_child = spawn_pactl(&["list"]);
    let info = wait_stdout(info_child);
    let list_json = wait_stdout(list_child);
    if let Some(server) = parse_list(&info, &list_json) {
        return server;
    }
    let sinks_child = spawn_pactl(&["list", "sinks"]);
    let sources_child = spawn_pactl(&["list", "sources"]);
    let inputs_child = spawn_pactl(&["list", "sink-inputs"]);
    parse(
        &info,
        &wait_stdout(sinks_child),
        &wait_stdout(sources_child),
        &wait_stdout(inputs_child),
    )
}

/// Fetches only `info` and `list sinks` in parallel for quick-settings reads when no
/// `subscribe` stream is keeping the full cache warm.
pub(crate) fn read_sinks_json() -> (String, String) {
    let info_child = spawn_pactl(&["info"]);
    let sinks_child = spawn_pactl(&["list", "sinks"]);
    (wait_stdout(info_child), wait_stdout(sinks_child))
}

#[derive(Default)]
struct AudioCache {
    server: Option<Server>,
    subscribers: usize,
    optimistic_volume: Option<Volume>,
    /// Last non-zero uneven `(left, right)` balance seen per default sink, so moving volume to 0%
    /// and back up does not collapse the balance (#1406).
    remembered_balance: Option<(String, (u8, u8))>,
}

static AUDIO_CACHE: OnceLock<Mutex<AudioCache>> = OnceLock::new();

fn cache() -> &'static Mutex<AudioCache> {
    AUDIO_CACHE.get_or_init(|| Mutex::new(AudioCache::default()))
}

fn store_server(server: Server) {
    if let Ok(mut guard) = cache().lock() {
        guard.server = Some(server);
        guard.optimistic_volume = None;
    }
}

/// The server's account now. When [`subscribe`] is active, returns the snapshot refreshed off
/// the main thread so event callbacks never block spawning subprocesses.
pub fn read() -> Server {
    if let Ok(guard) = cache().lock()
        && guard.subscribers > 0
        && let Some(server) = &guard.server
    {
        return server.clone();
    }
    let server = read_uncached();
    store_server(server.clone());
    server
}

pub(crate) fn cached_or_fresh_sinks() -> Vec<crate::Sink> {
    if let Ok(guard) = cache().lock()
        && guard.subscribers > 0
        && let Some(server) = &guard.server
    {
        return sinks_from_server(server);
    }
    let (info, sinks) = read_sinks_json();
    let parsed = crate::parse_pactl_sinks(&info, &sinks);
    if !parsed.is_empty()
        && let Ok(mut guard) = cache().lock()
        && guard.server.is_none()
    {
        guard.server = Some(parse(&info, &sinks, "[]", "[]"));
    }
    parsed
}

pub(crate) fn cached_or_fresh_volume() -> Option<Volume> {
    if let Ok(guard) = cache().lock() {
        if let Some(v) = guard.optimistic_volume {
            return Some(v);
        }
        if guard.subscribers > 0
            && let Some(server) = &guard.server
            && let Some(v) = volume_from_server(server)
        {
            return Some(v);
        }
    }
    let (info, sinks) = read_sinks_json();
    crate::parse_pactl_volume(&info, &sinks)
}

// ---- Coalescing background command worker ----

enum AudioAction {
    ToggleMute,
    SetDefaultNode(u32),
    SetStreamMute(u32, bool),
}

#[derive(Default)]
struct PendingAudioOps {
    default_volume: Option<u8>,
    sink_sides: BTreeMap<String, (u8, u8)>,
    source_volume: BTreeMap<String, u8>,
    stream_volume: BTreeMap<u32, u8>,
    actions: VecDeque<AudioAction>,
}

impl PendingAudioOps {
    fn is_empty(&self) -> bool {
        self.default_volume.is_none()
            && self.sink_sides.is_empty()
            && self.source_volume.is_empty()
            && self.stream_volume.is_empty()
            && self.actions.is_empty()
    }

    fn take_all(&mut self) -> PendingAudioOps {
        std::mem::take(self)
    }
}

struct AudioWorker {
    pending: Arc<(Mutex<PendingAudioOps>, Condvar)>,
    _worker: std::thread::JoinHandle<()>,
}

static AUDIO_WORKER: OnceLock<AudioWorker> = OnceLock::new();

fn worker() -> &'static AudioWorker {
    AUDIO_WORKER.get_or_init(|| {
        let pending = Arc::new((Mutex::new(PendingAudioOps::default()), Condvar::new()));
        let bg = Arc::clone(&pending);
        let worker = std::thread::spawn(move || {
            let (lock, cv) = &*bg;
            loop {
                let batch = {
                    let Ok(mut guard) = lock.lock() else {
                        return;
                    };
                    while guard.is_empty() {
                        match cv.wait(guard) {
                            Ok(g) => guard = g,
                            Err(_) => return,
                        }
                    }
                    guard.take_all()
                };
                execute_batch(batch);
            }
        });
        AudioWorker {
            pending,
            _worker: worker,
        }
    })
}

fn enqueue(update: impl FnOnce(&mut PendingAudioOps)) {
    let (lock, cv) = &*worker().pending;
    if let Ok(mut guard) = lock.lock() {
        update(&mut guard);
        cv.notify_one();
    }
}

fn run_pactl_change(args: &[&str]) -> bool {
    match Command::new("pactl").args(args).status() {
        Ok(status) => status.success(),
        Err(e) => {
            tracing::warn!("pactl: {e}");
            false
        }
    }
}

fn execute_batch(batch: PendingAudioOps) {
    for action in batch.actions {
        match action {
            AudioAction::ToggleMute => {
                if !run_pactl_change(&["set-sink-mute", "@DEFAULT_SINK@", "toggle"]) {
                    super::run_wpctl(&["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]);
                }
            }
            AudioAction::SetDefaultNode(id) => {
                let resolved = cache().lock().ok().and_then(|g| {
                    let server = g.server.as_ref()?;
                    if let Some(s) = server.sinks.iter().find(|n| n.object_id == Some(id)) {
                        return Some(("set-default-sink", s.name.clone()));
                    }
                    if let Some(s) = server.sources.iter().find(|n| n.object_id == Some(id)) {
                        return Some(("set-default-source", s.name.clone()));
                    }
                    None
                });
                let done = resolved
                    .as_ref()
                    .is_some_and(|(cmd, name)| run_pactl_change(&[cmd, name]));
                if !done {
                    let id_str = id.to_string();
                    super::run_wpctl(&["set-default", &id_str]);
                }
            }
            AudioAction::SetStreamMute(id, muted) => {
                let id_str = id.to_string();
                let flag = if muted { "1" } else { "0" };
                let _ = run_pactl_change(&["set-sink-input-mute", &id_str, flag]);
            }
        }
    }
    if let Some(percent) = batch.default_volume {
        let clamped = percent.min(100);
        // Use the live cache when `subscribe` is keeping it fresh; otherwise query PipeWire on
        // this background worker thread so we see balance changes made in Settings -> Sound.
        let snapshot = cache()
            .lock()
            .ok()
            .and_then(|g| (g.subscribers > 0).then(|| g.server.clone()).flatten())
            .unwrap_or_else(|| {
                let (info, sinks) = read_sinks_json();
                parse(&info, &sinks, "[]", "[]")
            });
        let target = cache()
            .lock()
            .ok()
            .map_or(VolumeTarget::Scalar(clamped), |mut g| {
                plan_default_volume(&snapshot, clamped, &mut g.remembered_balance)
            });
        let ok = match &target {
            VolumeTarget::Stereo { sink, left, right } => {
                let l = format!("{left}%");
                let r = format!("{right}%");
                run_pactl_change(&["set-sink-volume", sink, &l, &r])
            }
            VolumeTarget::Scalar(pct) => {
                let arg = format!("{pct}%");
                run_pactl_change(&["set-sink-volume", "@DEFAULT_SINK@", &arg])
            }
        };
        if !ok {
            let arg = format!("{:.2}", f64::from(clamped) / 100.0);
            super::run_wpctl(&["set-volume", "@DEFAULT_AUDIO_SINK@", &arg]);
        } else if let VolumeTarget::Stereo { sink, left, right } = target
            && let Ok(mut guard) = cache().lock()
            && let Some(server) = guard.server.as_mut()
            && let Some(node) = server.sinks.iter_mut().find(|n| n.name == sink)
        {
            node.sides = Some((left, right));
            node.percent = left.max(right);
        }
    }
    for (name, (left, right)) in batch.sink_sides {
        let l = format!("{}%", left.min(100));
        let r = format!("{}%", right.min(100));
        let _ = run_pactl_change(&["set-sink-volume", &name, &l, &r]);
    }
    for (name, percent) in batch.source_volume {
        let pct = format!("{}%", percent.min(100));
        let _ = run_pactl_change(&["set-source-volume", &name, &pct]);
    }
    for (id, percent) in batch.stream_volume {
        let id_str = id.to_string();
        let pct = format!("{}%", percent.min(100));
        let _ = run_pactl_change(&["set-sink-input-volume", &id_str, &pct]);
    }
    if let Ok(mut guard) = cache().lock() {
        guard.optimistic_volume = None;
    }
}

pub(crate) fn queue_default_volume(percent: u8) {
    let clamped = percent.min(100);
    if let Ok(mut guard) = cache().lock() {
        let muted = guard
            .optimistic_volume
            .map(|v| v.muted)
            .or_else(|| {
                guard
                    .server
                    .as_ref()
                    .and_then(volume_from_server)
                    .map(|v| v.muted)
            })
            .unwrap_or(false);
        guard.optimistic_volume = Some(Volume {
            percent: clamped,
            muted,
        });
    }
    enqueue(|ops| ops.default_volume = Some(clamped));
}

pub(crate) fn queue_toggle_mute() {
    if let Ok(mut guard) = cache().lock() {
        let current = guard
            .optimistic_volume
            .or_else(|| guard.server.as_ref().and_then(volume_from_server));
        if let Some(v) = current {
            guard.optimistic_volume = Some(Volume {
                percent: v.percent,
                muted: !v.muted,
            });
        }
    }
    enqueue(|ops| ops.actions.push_back(AudioAction::ToggleMute));
}

pub(crate) fn queue_default_sink(id: u32) {
    enqueue(|ops| ops.actions.push_back(AudioAction::SetDefaultNode(id)));
}

/// The left and right channels of an output.
pub fn set_sink_sides(name: &str, left: u8, right: u8) {
    let key = name.to_owned();
    let pair = (left.min(100), right.min(100));
    if let Ok(mut guard) = cache().lock() {
        if pair.0 != pair.1 {
            guard.remembered_balance = Some((key.clone(), pair));
        } else if pair.0 > 0
            && guard
                .remembered_balance
                .as_ref()
                .is_some_and(|(sink, _)| sink == &key)
        {
            guard.remembered_balance = None;
        }
    }
    enqueue(|ops| {
        ops.sink_sides.insert(key, pair);
    });
}

pub fn set_source_volume(name: &str, percent: u8) {
    let key = name.to_owned();
    let pct = percent.min(100);
    enqueue(|ops| {
        ops.source_volume.insert(key, pct);
    });
}

pub fn set_stream_volume(id: u32, percent: u8) {
    let pct = percent.min(100);
    enqueue(|ops| {
        ops.stream_volume.insert(id, pct);
    });
}

pub fn set_stream_mute(id: u32, muted: bool) {
    enqueue(|ops| {
        ops.actions.push_back(AudioAction::SetStreamMute(id, muted));
    });
}

/// A child that is ended and whose worker thread is joined when its handle is dropped (`TAU-A020`).
pub struct Running {
    child: Child,
    worker: Option<std::thread::JoinHandle<()>>,
    tracks_subscriber: bool,
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.tracks_subscriber
            && let Ok(mut guard) = cache().lock()
        {
            guard.subscribers = guard.subscribers.saturating_sub(1);
        }
        if let Err(e) = self.child.kill().and_then(|()| self.child.wait().map(drop)) {
            tracing::warn!("sound: {e}");
        }
        if let Some(worker) = self.worker.take()
            && worker.thread().id() != std::thread::current().id()
            && worker.join().is_err()
        {
            tracing::warn!("sound: worker thread panicked");
        }
    }
}

/// Whether a line of `pactl subscribe` says something the page shows has changed. Clients come
/// and go with every `pactl` call of ours, and recorders are not listed.
fn moves(line: &str) -> bool {
    line.rsplit_once(" on ").is_some_and(|(_, object)| {
        ["sink ", "source ", "sink-input ", "server", "card "]
            .iter()
            .any(|kind| object.starts_with(kind))
    })
}

/// Calls `changed` from a thread of its own whenever the server reports a change, until the
/// handle is dropped. Refreshes the shared snapshot off the main thread before invoking
/// `changed` so UI handlers do not block spawning subprocesses.
pub fn subscribe(changed: impl Fn() + Send + 'static) -> Option<Running> {
    let mut child = Command::new("pactl")
        .arg("subscribe")
        .env("LC_MESSAGES", "C")
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let out = std::io::BufReader::new(child.stdout.take()?);
    if let Ok(mut guard) = cache().lock() {
        guard.subscribers = guard.subscribers.saturating_add(1);
    }
    let worker = std::thread::spawn(move || {
        use std::io::BufRead;
        for line in out.lines().map_while(Result::ok) {
            if moves(&line) {
                store_server(read_uncached());
                changed();
            }
        }
    });
    Some(Running {
        child,
        worker: Some(worker),
        tracks_subscriber: true,
    })
}

/// The meter's height for a block of samples: the peak on a 48 dB scale, 0 to 100.
pub fn level(samples: &[u8]) -> u8 {
    let (pairs, _) = samples.as_chunks::<2>();
    let peak = pairs
        .iter()
        .map(|pair| i16::from_le_bytes(*pair).unsigned_abs())
        .max()
        .unwrap_or(0);
    if peak == 0 {
        return 0;
    }
    let decibels = 20.0 * (f64::from(peak) / f64::from(i16::MAX)).log10();
    let height = ((decibels + 48.0) / 48.0 * 100.0).clamp(0.0, 100.0).round();
    (0..=100u8).find(|n| f64::from(*n) >= height).unwrap_or(100)
}

/// Listens to the microphone in use and calls `heard` with its level, from a thread of its own,
/// some twenty times a second, until the handle is dropped. Nothing is kept.
pub fn listen(heard: impl Fn(u8) + Send + 'static) -> Option<Running> {
    let mut child = Command::new("parec")
        .args([
            "--raw",
            "--format=s16le",
            "--rate=8000",
            "--channels=1",
            "--latency-msec=50",
            "--client-name=alder-level",
            "--device=@DEFAULT_SOURCE@",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let worker = std::thread::spawn(move || {
        // 50 ms of 16-bit mono.
        let mut block = [0u8; 800];
        while out.read_exact(&mut block).is_ok() {
            heard(level(&block));
        }
    });
    Some(Running {
        child,
        worker: Some(worker),
        tracks_subscriber: false,
    })
}

const RATE: u32 = 48_000;

/// One second of the test tone as interleaved 16-bit stereo: two soft notes on one side and
/// silence on the other.
pub fn tone(right: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 0..RATE {
        let t = f64::from(i) / f64::from(RATE);
        // Two notes of 0.3 s with a short fade at each end, then a rest.
        let (note, at) = match t {
            t if t < 0.3 => (523.25, t),
            t if t < 0.6 => (659.25, t - 0.3),
            _ => (0.0, 0.0),
        };
        let fade = (at.min(0.3 - at) / 0.02).clamp(0.0, 1.0);
        let value = (TAU * note * at).sin() * fade * 0.4 * f64::from(i16::MAX);
        #[expect(clippy::cast_possible_truncation, reason = "within 0.4 of full scale")]
        let value = value as i16;
        let (l, r) = if right { (0, value) } else { (value, 0) };
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&r.to_le_bytes());
    }
    out
}

/// Plays the test tone on one side of `sink` until the handle is dropped.
pub fn play_tone(sink: &str, right: bool) -> Option<Running> {
    let mut child = Command::new("pacat")
        .args([
            "--playback",
            "--raw",
            "--format=s16le",
            "--rate=48000",
            "--channels=2",
            "--latency-msec=100",
            &format!("--client-name={TONE_CLIENT}"),
            &format!("--device={sink}"),
        ])
        .stdin(Stdio::piped())
        .spawn()
        .ok()?;
    let mut into = child.stdin.take()?;
    let second = tone(right);
    // Ends when the pipe closes, which is when the child is killed.
    let worker = std::thread::spawn(move || while into.write_all(&second).is_ok() {});
    Some(Running {
        child,
        worker: Some(worker),
        tracks_subscriber: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = r#"{"default_sink_name":"out.speaker","default_source_name":"in.mic"}"#;
    const SINKS: &str = r#"[
      {"name":"auto_null","description":"Dummy Output"},
      {"name":"out.speaker","description":"Built-in Audio","mute":false,
       "volume":{"front-left":{"value_percent":"40%"},"front-right":{"value_percent":"20%"}},
       "active_port":"analog-output-speaker",
       "ports":[{"name":"analog-output-speaker","type":"Speaker"}],
       "properties":{"object.id":"47","device.bus":"pci"}},
      {"name":"bluez_output.1","description":"Headset","mute":true,
       "volume":{"mono":{"value_percent":"130%"}},
       "properties":{"device.api":"bluez5","device.form_factor":"headset","api.bluez5.profile":"a2dp-sink"}}
    ]"#;
    const SOURCES: &str = r#"[
      {"name":"out.speaker.monitor","description":"Monitor","properties":{"device.class":"monitor"}},
      {"name":"in.mic","description":"Built-in Mic","properties":{"object.id":"48"}}
    ]"#;
    const INPUTS: &str = r#"[
      {"index":7,"corked":false,"mute":false,"volume":{"mono":{"value_percent":"100%"}},
       "properties":{"application.name":"Chrome","application.icon_name":"google-chrome"}},
      {"index":8,"corked":true,"properties":{"application.name":"Paused"}},
      {"index":9,"corked":false,"properties":{"application.name":"alder-test-tone"}}
    ]"#;

    #[test]
    fn the_server_is_read_without_monitors_dummies_or_our_own_tone() {
        let server = parse(INFO, SINKS, SOURCES, INPUTS);
        assert_eq!(
            server
                .sinks
                .iter()
                .map(|n| n.name.as_str())
                .collect::<Vec<_>>(),
            ["out.speaker", "bluez_output.1"]
        );
        let speaker = &server.sinks[0];
        assert_eq!(
            (speaker.object_id, speaker.percent, speaker.sides),
            (Some(47), 40, Some((40, 20)))
        );
        assert_eq!(speaker.port_type, "Speaker");
        let headset = &server.sinks[1];
        assert_eq!((headset.bus.as_str(), headset.percent), ("bluetooth", 100));
        assert!(headset.muted && headset.sides.is_none());
        assert_eq!(server.sources.len(), 1);
        assert_eq!(server.default_sink.as_deref(), Some("out.speaker"));
        assert_eq!(server.default_source.as_deref(), Some("in.mic"));
        assert_eq!(server.playing.len(), 1);
        assert_eq!(server.playing[0].app, "Chrome");
    }

    #[test]
    fn combined_pactl_list_matches_split_parse() {
        let combined = format!(r#"{{"sinks":{SINKS},"sources":{SOURCES},"sink_inputs":{INPUTS}}}"#);
        let from_list = parse_list(INFO, &combined).expect("valid combined list");
        let from_split = parse(INFO, SINKS, SOURCES, INPUTS);
        assert_eq!(from_list, from_split);
        assert!(parse_list(INFO, "[]").is_none());
        assert!(parse_list(INFO, "not json").is_none());
    }

    #[test]
    fn no_server_is_nothing_there() {
        assert_eq!(parse("", "", "", ""), Server::default());
        assert_eq!(parse("{", "7", "[{}]", "[{}]"), Server::default());
    }

    #[test]
    fn only_what_the_page_shows_counts_as_a_change() {
        assert!(moves("Event 'change' on sink #47"));
        assert!(moves("Event 'new' on sink-input #7"));
        assert!(moves("Event 'change' on server #0"));
        assert!(!moves("Event 'new' on client #90"));
        assert!(!moves("Event 'new' on source-output #3"));
    }

    #[test]
    fn the_tone_is_on_one_side_only() {
        for right in [false, true] {
            let bytes = tone(right);
            let (mut left, mut other) = (Vec::new(), Vec::new());
            for [a, b, c, d] in bytes.as_chunks::<4>().0 {
                left.extend_from_slice(&[*a, *b]);
                other.extend_from_slice(&[*c, *d]);
            }
            assert_eq!(level(&left) == 0, right);
            assert_eq!(level(&other) == 0, !right);
        }
    }

    #[test]
    fn the_level_is_silent_at_silence_and_full_at_full_scale() {
        assert_eq!(level(&[0; 16]), 0);
        assert_eq!(level(&i16::MIN.to_le_bytes()), 100);
        assert_eq!(level(&16_384i16.to_le_bytes()), 87);
    }

    #[test]
    fn pending_audio_ops_coalesce_slider_drags() {
        let mut ops = PendingAudioOps::default();
        for pct in [10, 25, 40, 62, 75] {
            ops.default_volume = Some(pct);
            ops.sink_sides.insert("out.speaker".into(), (pct, pct));
            ops.stream_volume.insert(7, pct);
        }
        assert_eq!(ops.default_volume, Some(75));
        assert_eq!(ops.sink_sides.get("out.speaker"), Some(&(75, 75)));
        assert_eq!(ops.stream_volume.get(&7), Some(&75));
        let taken = ops.take_all();
        assert!(ops.is_empty());
        assert_eq!(taken.default_volume, Some(75));
    }

    #[test]
    fn scale_sides_preserves_balance_and_handles_boundaries() {
        // Balanced channels stay equal at every target including 0% and 100%.
        assert_eq!(scale_sides((50, 50), 80), (80, 80));
        assert_eq!(scale_sides((50, 50), 0), (0, 0));
        assert_eq!(scale_sides((50, 50), 100), (100, 100));
        assert_eq!(scale_sides((0, 0), 65), (65, 65));

        // Left-biased (2:1) preserves ratio across scaling and clamping.
        assert_eq!(scale_sides((80, 40), 60), (60, 30));
        assert_eq!(scale_sides((80, 40), 100), (100, 50));
        assert_eq!(scale_sides((80, 40), 150), (100, 50));
        assert_eq!(scale_sides((80, 40), 0), (0, 0));
        // Hard-left keeps right silent.
        assert_eq!(scale_sides((80, 0), 50), (50, 0));
        assert_eq!(scale_sides((80, 0), 100), (100, 0));

        // Right-biased (1:4) preserves ratio across scaling and boundaries.
        assert_eq!(scale_sides((20, 80), 40), (10, 40));
        assert_eq!(scale_sides((20, 80), 100), (25, 100));
        assert_eq!(scale_sides((20, 80), 0), (0, 0));
        // Hard-right keeps left silent.
        assert_eq!(scale_sides((0, 60), 50), (0, 50));
        assert_eq!(scale_sides((0, 60), 100), (0, 100));

        // Nearest-integer rounding (100:33 at 50 -> 16.5 rounds to 17).
        assert_eq!(scale_sides((100, 33), 50), (50, 17));
    }

    #[test]
    fn plan_default_volume_preserves_balance_across_zero_and_respects_centering() {
        let sink = |name: &str, sides: Option<(u8, u8)>| Node {
            name: name.to_owned(),
            percent: sides.map_or(50, |(l, r)| l.max(r)),
            sides,
            ..Node::default()
        };
        let mut remembered = None;

        // Balanced stereo -> scalar.
        let balanced = Server {
            sinks: vec![sink("out.speaker", Some((50, 50)))],
            default_sink: Some("out.speaker".into()),
            ..Server::default()
        };
        assert_eq!(
            plan_default_volume(&balanced, 70, &mut remembered),
            VolumeTarget::Scalar(70)
        );
        assert!(remembered.is_none());

        // Mono sink -> scalar.
        let mono = Server {
            sinks: vec![sink("bluez.headset", None)],
            default_sink: Some("bluez.headset".into()),
            ..Server::default()
        };
        assert_eq!(
            plan_default_volume(&mono, 70, &mut remembered),
            VolumeTarget::Scalar(70)
        );

        // Left-biased sink -> scaled stereo preserving 2:1 balance.
        let left_biased = Server {
            sinks: vec![sink("out.speaker", Some((80, 40)))],
            default_sink: Some("out.speaker".into()),
            ..Server::default()
        };
        assert_eq!(
            plan_default_volume(&left_biased, 60, &mut remembered),
            VolumeTarget::Stereo {
                sink: "out.speaker".into(),
                left: 60,
                right: 30,
            }
        );

        // Dragging down to 0% and back up restores the remembered balance.
        let zeroed = Server {
            sinks: vec![sink("out.speaker", Some((0, 0)))],
            default_sink: Some("out.speaker".into()),
            ..Server::default()
        };
        assert_eq!(
            plan_default_volume(&zeroed, 100, &mut remembered),
            VolumeTarget::Stereo {
                sink: "out.speaker".into(),
                left: 100,
                right: 50,
            }
        );

        // Switching to a different sink at (0, 0) does not inherit the first sink's balance.
        let other_zeroed = Server {
            sinks: vec![sink("out.hdmi", Some((0, 0)))],
            default_sink: Some("out.hdmi".into()),
            ..Server::default()
        };
        assert_eq!(
            plan_default_volume(&other_zeroed, 50, &mut remembered),
            VolumeTarget::Scalar(50)
        );

        // Re-centering the original sink clears the remembered balance.
        assert_eq!(
            plan_default_volume(&balanced, 40, &mut remembered),
            VolumeTarget::Scalar(40)
        );
        assert!(remembered.is_none());
    }
}
