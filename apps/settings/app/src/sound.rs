//! The model's sound port on the machine: what `alder-system` reads, as the model's devices, and
//! the model's commands as changes. The volume, the mute and the device in use go through the
//! same functions quick settings uses.

use std::cell::RefCell;

use alder_settings_model::sound::{
    Balance, Device, DeviceId, Form, Heard, Loudness, Side, SoundCommand, SoundPort, Stream,
    StreamId, Transport,
};
use alder_system::sound::{self as server, Node, Running, Server};

/// The sound server of this session.
#[derive(Default)]
pub struct Machine {
    /// What was last read, for the names a command needs.
    last: RefCell<Server>,
    tone: RefCell<Option<Running>>,
}

fn device(node: &Node) -> Device {
    let transport = match (node.bus.as_str(), node.port_type.as_str()) {
        ("bluetooth", _) => Transport::Bluetooth,
        (_, "HDMI") => Transport::Hdmi,
        _ if node.name.contains("hdmi") => Transport::Hdmi,
        ("usb", _) => Transport::Usb,
        ("pci" | "platform" | "isa", _) => Transport::BuiltIn,
        _ => Transport::Other,
    };
    let form = match (node.form_factor.as_str(), node.port_type.as_str()) {
        ("headset" | "handsfree", _) | (_, "Headset") => Form::Headset,
        ("headphone", _) | (_, "Headphones") => Form::Headphones,
        ("speaker", _) | (_, "Speaker") => Form::Speaker,
        ("microphone", _) | (_, "Mic") => Form::Microphone,
        _ => Form::Other,
    };
    Device {
        id: DeviceId(node.name.clone()),
        description: node.description.clone(),
        transport,
        form,
        calls: node.profile.starts_with("headset") || node.profile.starts_with("handsfree"),
    }
}

/// Where two channels put the sound: how much quieter the weaker side is than the louder.
fn balance((left, right): (u8, u8)) -> Balance {
    let loud = i32::from(left.max(right));
    let gap = i32::from(right) - i32::from(left);
    Balance::new(gap.saturating_mul(100).checked_div(loud).unwrap_or(0))
}

/// The two channels that put `percent` at `balance`.
fn sides(percent: u8, balance: Balance) -> (u8, u8) {
    let weaker = |toward: i32| {
        let share = 100_i32.saturating_sub(toward.max(0));
        u8::try_from(i32::from(percent).saturating_mul(share) / 100).unwrap_or(percent)
    };
    let value = i32::from(balance.value());
    (weaker(value), weaker(value.saturating_neg()))
}

fn loudness(node: &Node) -> Loudness {
    Loudness {
        percent: node.percent,
        muted: node.muted,
    }
}

fn heard(server: &Server, laptop: bool) -> Heard {
    let find = |nodes: &[Node], name: &Option<String>| {
        nodes
            .iter()
            .find(|n| Some(&n.name) == name.as_ref())
            .cloned()
    };
    let output = find(&server.sinks, &server.default_sink);
    let input = find(&server.sources, &server.default_source);
    Heard {
        outputs: server.sinks.iter().map(device).collect(),
        output: output.as_ref().map(|n| DeviceId(n.name.clone())),
        volume: output.as_ref().map(loudness),
        balance: output.as_ref().and_then(|n| n.sides).map(balance),
        inputs: server.sources.iter().map(device).collect(),
        input: input.as_ref().map(|n| DeviceId(n.name.clone())),
        input_volume: input.as_ref().map(loudness),
        streams: server
            .playing
            .iter()
            .map(|p| Stream {
                id: StreamId(p.id),
                app: if p.event {
                    "System sounds".to_owned()
                } else {
                    p.app.clone()
                },
                icon: if p.event {
                    Some("dev.alderlinux.Settings".to_owned())
                } else {
                    p.icon.clone()
                },
                volume: Loudness {
                    percent: p.percent,
                    muted: p.muted,
                },
            })
            .collect(),
        laptop,
    }
}

impl Machine {
    fn node_id(&self, id: &DeviceId) -> Option<u32> {
        let last = self.last.borrow();
        last.sinks
            .iter()
            .chain(&last.sources)
            .find(|n| n.name == id.0)
            .and_then(|n| n.object_id)
    }
}

impl SoundPort for Machine {
    fn read(&self) -> Heard {
        let server = server::read();
        let laptop = alder_system::System::connect().is_some_and(|s| s.battery().is_some());
        let mut heard = heard(&server, laptop);
        // The output's volume as quick settings reads it, so that the two agree.
        if let (Some(loudness), Some(panel)) = (heard.volume.as_mut(), alder_system::volume()) {
            *loudness = Loudness {
                percent: panel.percent,
                muted: panel.muted,
            };
        }
        *self.last.borrow_mut() = server;
        heard
    }

    fn apply(&self, command: &SoundCommand) {
        let sink = self.last.borrow().default_sink.clone();
        let source = self.last.borrow().default_source.clone();
        let set_sides = |percent, balance| {
            if let Some(sink) = &sink {
                let (left, right) = sides(percent, balance);
                server::set_sink_sides(sink, left, right);
            }
        };
        match command {
            SoundCommand::UseOutput(id) | SoundCommand::UseInput(id) => {
                if let Some(node) = self.node_id(id) {
                    alder_system::set_default_sink(node);
                }
            }
            // One value for both channels is what the panel does; keep an uneven pair uneven.
            SoundCommand::Volume(percent, balance) if *balance == Balance::CENTRE => {
                alder_system::set_volume(*percent);
            }
            SoundCommand::Volume(percent, balance) | SoundCommand::Balance(percent, balance) => {
                set_sides(*percent, *balance);
            }
            SoundCommand::ToggleMute => alder_system::toggle_mute(),
            SoundCommand::InputVolume(percent) => {
                if let Some(source) = &source {
                    server::set_source_volume(source, *percent);
                }
            }
            SoundCommand::AppVolume(ids, percent) => {
                for id in ids {
                    server::set_stream_volume(id.0, *percent);
                }
            }
            SoundCommand::AppMute(ids, muted) => {
                for id in ids {
                    server::set_stream_mute(id.0, *muted);
                }
            }
            SoundCommand::PlayTone(side) => {
                let mut tone = self.tone.borrow_mut();
                // End the old one first, so the two never overlap.
                *tone = None;
                *tone = sink
                    .as_deref()
                    .and_then(|sink| server::play_tone(sink, *side == Side::Right));
            }
            SoundCommand::StopTone => *self.tone.borrow_mut() = None,
        }
    }
}

impl Machine {
    /// Whether a tone that was asked for is playing.
    pub fn playing(&self) -> bool {
        self.tone.borrow().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_and_balance_go_there_and_back() {
        for percent in [20, 45, 100] {
            for value in [-100, -50, 0, 25, 100] {
                let pair = sides(percent, Balance::new(value));
                assert_eq!(pair.0.max(pair.1), percent);
                let back = i32::from(balance(pair).value());
                assert!((back - value).abs() <= 5, "{percent} {value} {back}");
            }
        }
        assert_eq!(balance((0, 0)), Balance::CENTRE);
    }

    #[test]
    fn a_node_reads_as_its_device() {
        let node = |bus: &str, form: &str, port: &str| {
            let d = device(&Node {
                bus: bus.into(),
                form_factor: form.into(),
                port_type: port.into(),
                ..Node::default()
            });
            (d.transport, d.form)
        };
        assert_eq!(
            node("pci", "", "Speaker"),
            (Transport::BuiltIn, Form::Speaker)
        );
        assert_eq!(node("pci", "", "HDMI"), (Transport::Hdmi, Form::Other));
        assert_eq!(
            node("bluetooth", "headset", ""),
            (Transport::Bluetooth, Form::Headset)
        );
        assert_eq!(
            node("usb", "microphone", ""),
            (Transport::Usb, Form::Microphone)
        );
        assert_eq!(node("", "", ""), (Transport::Other, Form::Other));
    }
}
