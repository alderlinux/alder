//! What Settings' Sound page reads and changes beyond the volume quick settings has: every
//! output and microphone, each app's stream, the two channels of an output, the microphone's
//! level and a test tone. Edge code over PipeWire's PulseAudio server (`pactl`, `parec`,
//! `pacat`). The volume, mute and the output in use stay with the crate's `wpctl` functions, so
//! the panel and the page change one thing one way.

use std::f64::consts::TAU;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};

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
    Some(Node {
        name: name.to_owned(),
        object_id: prop(value, "object.id").parse().ok(),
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

fn list<T>(json: &str, item: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    serde_json::from_str::<Value>(json)
        .ok()
        .as_ref()
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(item).collect())
        .unwrap_or_default()
}

/// The server's account from `pactl --format=json`: `info`, `list sinks`, `list sources` and
/// `list sink-inputs`. Text that does not read is nothing there, never a wrong device.
pub fn parse(info: &str, sinks: &str, sources: &str, inputs: &str) -> Server {
    let info: Value = serde_json::from_str(info).unwrap_or_default();
    let sinks = list(sinks, node);
    let sources = list(sources, |v| {
        let monitor = text(v, "name").ends_with(".monitor") || prop(v, "device.class") == "monitor";
        if monitor { None } else { node(v) }
    });
    let default = |key: &str, nodes: &[Node]| {
        let name = text(&info, key);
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
        playing: list(inputs, playing),
    }
}

fn pactl(args: &[&str]) -> String {
    Command::new("pactl")
        // Its JSON writes decimals in the locale's way otherwise.
        .env("LC_NUMERIC", "C")
        .arg("--format=json")
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// The server's account now.
pub fn read() -> Server {
    parse(
        &pactl(&["info"]),
        &pactl(&["list", "sinks"]),
        &pactl(&["list", "sources"]),
        &pactl(&["list", "sink-inputs"]),
    )
}

fn change(args: &[&str]) {
    super::run(Command::new("pactl").args(args).status());
}

/// The left and right channels of an output.
pub fn set_sink_sides(name: &str, left: u8, right: u8) {
    change(&[
        "set-sink-volume",
        name,
        &format!("{}%", left.min(100)),
        &format!("{}%", right.min(100)),
    ]);
}

pub fn set_source_volume(name: &str, percent: u8) {
    change(&["set-source-volume", name, &format!("{}%", percent.min(100))]);
}

pub fn set_stream_volume(id: u32, percent: u8) {
    change(&[
        "set-sink-input-volume",
        &id.to_string(),
        &format!("{}%", percent.min(100)),
    ]);
}

pub fn set_stream_mute(id: u32, muted: bool) {
    change(&[
        "set-sink-input-mute",
        &id.to_string(),
        if muted { "1" } else { "0" },
    ]);
}

/// A child that is ended when its handle is dropped.
pub struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        if let Err(e) = self.0.kill().and_then(|()| self.0.wait().map(drop)) {
            tracing::warn!("sound: {e}");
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
/// handle is dropped.
pub fn subscribe(changed: impl Fn() + Send + 'static) -> Option<Running> {
    let mut child = Command::new("pactl")
        .arg("subscribe")
        .env("LC_MESSAGES", "C")
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let out = std::io::BufReader::new(child.stdout.take()?);
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in out.lines().map_while(Result::ok) {
            if moves(&line) {
                changed();
            }
        }
    });
    Some(Running(child))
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
    std::thread::spawn(move || {
        // 50 ms of 16-bit mono.
        let mut block = [0u8; 800];
        while out.read_exact(&mut block).is_ok() {
            heard(level(&block));
        }
    });
    Some(Running(child))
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
    std::thread::spawn(move || while into.write_all(&second).is_ok() {});
    Some(Running(child))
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
}
