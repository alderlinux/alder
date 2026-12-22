//! The Sound page (#416, `21d-settings-sound` and `21e-settings-sound-test-dark`): the port to
//! the sound server, its fake, the page's part of the state machine and what the page shows.
//!
//! As on the Appearance page, a control shows what the system says and never the click: a
//! command changes the machine, and the next [`SoundEvent::Heard`] says what it now is. The test
//! tone is the one thing the app itself makes, so its side is the app's own state.

use std::cell::RefCell;

use alder_view::{IconName, Label, Text, ViewError};

/// An output or an input, by the name the sound server knows it by.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeviceId(pub String);

/// One stream of sound an app is playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StreamId(pub u32);

/// How a device reaches the computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// Soldered in, or on the case's own sockets.
    BuiltIn,
    /// A display, over HDMI or DisplayPort.
    Hdmi,
    /// Bluetooth.
    Bluetooth,
    /// USB.
    Usb,
    /// Anything else: a network or a virtual device.
    Other,
}

/// What a device is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Speakers.
    Speaker,
    /// Headphones.
    Headphones,
    /// A headset, with a microphone of its own.
    Headset,
    /// A microphone.
    Microphone,
    /// Anything else.
    Other,
}

/// One output or input, as the sound server reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Its name to the server.
    pub id: DeviceId,
    /// The server's own words for it.
    pub description: String,
    /// How it is connected.
    pub transport: Transport,
    /// What it is.
    pub form: Form,
    /// A Bluetooth headset is in its call profile, not its music profile.
    pub calls: bool,
}

/// A loudness, 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loudness {
    /// 0 to 100.
    pub percent: u8,
    /// Silenced, whatever the percentage.
    pub muted: bool,
}

/// Where the sound sits between the two speakers: -100 all left, 0 centre, 100 all right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Balance(i8);

impl Balance {
    /// Both speakers alike.
    pub const CENTRE: Self = Self(0);

    /// Held to -100..=100.
    pub fn new(value: i32) -> Self {
        Self(i8::try_from(value.clamp(-100, 100)).unwrap_or(0))
    }

    /// -100 to 100.
    pub fn value(self) -> i8 {
        self.0
    }

    /// The words under "Balance".
    pub fn words(self) -> String {
        match self.0 {
            0 => "Centre".to_owned(),
            n if n < 0 => format!("{}% left", n.unsigned_abs()),
            n => format!("{n}% right"),
        }
    }
}

/// One app's stream, as the server reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    /// The stream.
    pub id: StreamId,
    /// The app's name.
    pub app: String,
    /// The app's icon by theme name, if the stream names one.
    pub icon: Option<String>,
    /// Its own volume.
    pub volume: Loudness,
}

/// Everything the sound server says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    /// Where sound can play.
    pub outputs: Vec<Device>,
    /// The output in use.
    pub output: Option<DeviceId>,
    /// Its volume: the number quick settings shows.
    pub volume: Option<Loudness>,
    /// Its balance, if it has a left and a right.
    pub balance: Option<Balance>,
    /// The microphones.
    pub inputs: Vec<Device>,
    /// The microphone in use.
    pub input: Option<DeviceId>,
    /// Its volume.
    pub input_volume: Option<Loudness>,
    /// What is playing.
    pub streams: Vec<Stream>,
    /// The computer is a laptop, which names its own speakers and microphone.
    pub laptop: bool,
}

/// One speaker of the pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The left one.
    Left,
    /// The right one.
    Right,
}

/// What the Sound page asks of the machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoundCommand {
    /// Play on this output from now on.
    UseOutput(DeviceId),
    /// Listen to this microphone from now on.
    UseInput(DeviceId),
    /// The output's volume, keeping this balance.
    Volume(u8, Balance),
    /// Mute or unmute the output.
    ToggleMute,
    /// The microphone's volume.
    InputVolume(u8),
    /// The balance, at this volume.
    Balance(u8, Balance),
    /// The volume of every stream of one app.
    AppVolume(Vec<StreamId>, u8),
    /// Mute or unmute every stream of one app.
    AppMute(Vec<StreamId>, bool),
    /// Play the test tone on one speaker, in place of any tone already playing.
    PlayTone(Side),
    /// Stop the test tone.
    StopTone,
}

/// Something that happened on the Sound page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoundEvent {
    /// The server's account: when the page opens, and after every change.
    Heard(Heard),
    /// The microphone's level now, 0 to 100.
    Level(u8),
    /// A row of Output.
    ChooseOutput(DeviceId),
    /// A row of Input.
    ChooseInput(DeviceId),
    /// The output's slider.
    SetVolume(u8),
    /// The speaker glyph beside it.
    ToggleMute,
    /// The microphone's slider.
    SetInputVolume(u8),
    /// The balance slider, -100 to 100.
    SetBalance(i32),
    /// An app's slider, by the row's place.
    SetAppVolume(Vec<StreamId>, u8),
    /// An app's speaker glyph.
    ToggleAppMute(Vec<StreamId>),
    /// Test, or Stop.
    Test,
    /// Left or Right while the tone plays.
    ToneOn(Side),
    /// The tone ended by itself or could not be played.
    ToneEnded,
}

/// The Sound page's part of the app's state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoundState {
    heard: Option<Heard>,
    tone: Option<Side>,
    level: u8,
    /// The microphone the person chose here.
    chosen: Option<DeviceId>,
}

impl SoundState {
    /// The speaker the test tone plays on, while it plays.
    pub fn tone(&self) -> Option<Side> {
        self.tone
    }

    /// The microphone to measure. Listening to a headset's microphone switches the headset to
    /// calls, so one in its music profile is measured only once the person has chosen it here.
    pub fn meter(&self) -> Option<&DeviceId> {
        let heard = self.heard.as_ref()?;
        let id = heard.input.as_ref()?;
        let device = heard.inputs.iter().find(|d| d.id == *id)?;
        let quiet = device.transport != Transport::Bluetooth
            || self.chosen.as_ref() == Some(id)
            || heard
                .outputs
                .iter()
                .any(|o| o.transport == Transport::Bluetooth && o.calls);
        quiet.then_some(id)
    }

    /// Stop the tone, if one plays: the page is being left.
    pub(crate) fn leave(&mut self) -> Option<SoundCommand> {
        self.level = 0;
        self.tone.take().map(|_| SoundCommand::StopTone)
    }
}

/// The next state and what the machine is asked. Nothing names a device or a stream the server
/// has not just reported, and no volume is over 100.
pub(crate) fn step(state: &mut SoundState, event: SoundEvent) -> Option<SoundCommand> {
    if let SoundEvent::Heard(heard) = event {
        let moved = state
            .heard
            .as_ref()
            .is_some_and(|old| old.output != heard.output);
        state.heard = Some(heard);
        let playable = state.heard.as_ref().is_some_and(|h| h.output.is_some());
        return match state.tone {
            Some(_) if !playable => {
                state.tone = None;
                Some(SoundCommand::StopTone)
            }
            // The tone follows the output in use.
            Some(side) if moved => Some(SoundCommand::PlayTone(side)),
            _ => None,
        };
    }
    let heard = state.heard.as_ref()?;
    let balance = heard.balance.unwrap_or_default();
    let listed = |devices: &[Device], id: &DeviceId, chosen: &Option<DeviceId>| {
        devices.iter().any(|d| d.id == *id) && chosen.as_ref() != Some(id)
    };
    let playing = |ids: &[StreamId]| {
        !ids.is_empty()
            && ids
                .iter()
                .all(|id| heard.streams.iter().any(|s| s.id == *id))
    };
    match event {
        SoundEvent::ChooseOutput(id) => {
            listed(&heard.outputs, &id, &heard.output).then_some(SoundCommand::UseOutput(id))
        }
        SoundEvent::ChooseInput(id) => listed(&heard.inputs, &id, &heard.input).then(|| {
            state.chosen = Some(id.clone());
            SoundCommand::UseInput(id)
        }),
        SoundEvent::SetVolume(percent) => heard
            .volume
            .filter(|now| now.percent != percent.min(100))
            .map(|_| SoundCommand::Volume(percent.min(100), balance)),
        SoundEvent::ToggleMute => heard.volume.map(|_| SoundCommand::ToggleMute),
        SoundEvent::SetInputVolume(percent) => heard
            .input_volume
            .filter(|now| now.percent != percent.min(100))
            .map(|_| SoundCommand::InputVolume(percent.min(100))),
        SoundEvent::SetBalance(value) => {
            let new = Balance::new(value);
            match (heard.volume, heard.balance) {
                (Some(volume), Some(now)) if now != new => {
                    Some(SoundCommand::Balance(volume.percent, new))
                }
                _ => None,
            }
        }
        SoundEvent::SetAppVolume(ids, percent) => {
            playing(&ids).then(|| SoundCommand::AppVolume(ids, percent.min(100)))
        }
        SoundEvent::ToggleAppMute(ids) => playing(&ids).then(|| {
            let all_muted = heard
                .streams
                .iter()
                .filter(|s| ids.contains(&s.id))
                .all(|s| s.volume.muted);
            SoundCommand::AppMute(ids, !all_muted)
        }),
        SoundEvent::Test => {
            if state.tone.take().is_some() {
                Some(SoundCommand::StopTone)
            } else if heard.output.is_some() {
                state.tone = Some(Side::Left);
                Some(SoundCommand::PlayTone(Side::Left))
            } else {
                None
            }
        }
        SoundEvent::ToneOn(side) => match state.tone {
            Some(now) if now != side => {
                state.tone = Some(side);
                Some(SoundCommand::PlayTone(side))
            }
            _ => None,
        },
        SoundEvent::ToneEnded => {
            state.tone = None;
            None
        }
        SoundEvent::Level(level) => {
            state.level = level.min(100);
            None
        }
        SoundEvent::Heard(_) => None,
    }
}

/// A row of Output or Input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceRow {
    /// The device.
    pub id: DeviceId,
    /// Its glyph.
    pub icon: IconName,
    /// Its name.
    pub title: Text,
    /// What it is and how it is connected.
    pub detail: Text,
    /// It is the one in use.
    pub chosen: bool,
    /// What assistive technology reads.
    pub label: Label,
}

/// A volume slider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeRow {
    /// 0 to 100.
    pub percent: u8,
    /// Silenced.
    pub muted: bool,
    /// The speaker glyph: crossed out when silent.
    pub icon: IconName,
}

/// The row shown while the test tone plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToneRow {
    /// Which speaker is playing.
    pub words: Text,
    /// The chosen half of Left and Right.
    pub side: Side,
}

/// One app that is playing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRow {
    /// Its streams: one row per app.
    pub streams: Vec<StreamId>,
    /// The app's name.
    pub title: Text,
    /// Its icon by theme name.
    pub icon: String,
    /// The loudest of its streams.
    pub volume: VolumeRow,
}

/// The Sound page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound {
    /// Nothing has been heard yet, so nothing is claimed about the machine.
    pub waiting: bool,
    /// The outputs.
    pub outputs: Vec<DeviceRow>,
    /// The volume of the output in use.
    pub volume: Option<VolumeRow>,
    /// "Test", or "Stop" while the tone plays; `None` with no output.
    pub test: Option<Text>,
    /// The tone, while it plays.
    pub tone: Option<ToneRow>,
    /// The balance, shown while the tone plays so it can be set by ear.
    pub balance: Option<Balance>,
    /// The microphones; empty says there is none.
    pub inputs: Vec<DeviceRow>,
    /// The microphone's volume.
    pub input_volume: Option<VolumeRow>,
    /// The microphone's level, 0 to 100.
    pub level: Option<u8>,
    /// What is playing; empty says nothing is.
    pub apps: Vec<AppRow>,
}

struct Words {
    icon: &'static str,
    title: String,
    detail: &'static str,
}

/// How an output reads in the list.
fn output_words(device: &Device, laptop: bool) -> Words {
    let own = || device.description.clone();
    let (icon, title, detail) = match (device.transport, device.form) {
        (Transport::Bluetooth, Form::Headset) if device.calls => {
            ("bluetooth", own(), "Bluetooth headset · Calls")
        }
        (Transport::Bluetooth, Form::Headset) => ("bluetooth", own(), "Bluetooth headset · Music"),
        (Transport::Bluetooth, Form::Headphones) => ("bluetooth", own(), "Bluetooth headphones"),
        (Transport::Bluetooth, Form::Speaker) => ("bluetooth", own(), "Bluetooth speaker"),
        (Transport::Bluetooth, _) => ("bluetooth", own(), "Bluetooth"),
        (Transport::Hdmi, _) => ("monitor", own(), "Over HDMI"),
        (Transport::Usb, _) => ("usb", own(), "USB"),
        (Transport::BuiltIn, Form::Headphones) => ("volume-2", "Headphones".into(), "Plugged in"),
        (Transport::BuiltIn, Form::Speaker) if laptop => {
            ("laptop", "Laptop speakers".into(), "Built in")
        }
        (Transport::BuiltIn, Form::Speaker) => ("volume-2", "Speakers".into(), "Built in"),
        (Transport::BuiltIn, _) => ("volume-2", own(), "Built in"),
        (Transport::Other, _) => ("volume-2", own(), ""),
    };
    Words {
        icon,
        title,
        detail,
    }
}

/// How a microphone reads in the list.
fn input_words(device: &Device, laptop: bool) -> Words {
    let own = || device.description.clone();
    let (icon, title, detail) = match device.transport {
        Transport::Bluetooth => (
            "bluetooth",
            format!("{} microphone", device.description),
            "Choosing it switches the headset to calls",
        ),
        Transport::Usb => ("usb", own(), "USB"),
        Transport::BuiltIn if device.form == Form::Headset => {
            ("volume-2", "Headset microphone".into(), "Plugged in")
        }
        Transport::BuiltIn if laptop => ("laptop", "Laptop microphone".into(), "Built in"),
        Transport::BuiltIn => ("volume-2", own(), "Built in"),
        Transport::Hdmi => ("monitor", own(), "Over HDMI"),
        Transport::Other => ("volume-2", own(), ""),
    };
    Words {
        icon,
        title,
        detail,
    }
}

fn rows(
    devices: &[Device],
    chosen: &Option<DeviceId>,
    words: impl Fn(&Device) -> Words,
) -> Result<Vec<DeviceRow>, ViewError> {
    devices
        .iter()
        .map(|device| {
            let words = words(device);
            // A device with no words of its own is still a row that can be chosen.
            let title = if words.title.trim().is_empty() {
                device.id.0.clone()
            } else {
                words.title
            };
            let label = if words.detail.is_empty() {
                title.clone()
            } else {
                format!("{title}, {}", words.detail)
            };
            Ok(DeviceRow {
                id: device.id.clone(),
                icon: IconName::new(words.icon)?,
                title: Text::new(title),
                detail: Text::new(words.detail),
                chosen: chosen.as_ref() == Some(&device.id),
                label: Label::new(label)?,
            })
        })
        .collect()
}

fn volume_row(loudness: Loudness) -> Result<VolumeRow, ViewError> {
    let glyph = if loudness.muted || loudness.percent == 0 {
        "volume-x"
    } else {
        "volume-2"
    };
    Ok(VolumeRow {
        percent: loudness.percent,
        muted: loudness.muted,
        icon: IconName::new(glyph)?,
    })
}

/// One row per app, in the order each first appears.
fn apps(streams: &[Stream]) -> Result<Vec<AppRow>, ViewError> {
    let mut apps: Vec<(Vec<StreamId>, &Stream, Loudness)> = Vec::new();
    for stream in streams {
        match apps
            .iter_mut()
            .find(|(_, first, _)| first.app == stream.app)
        {
            Some((ids, _, loud)) => {
                ids.push(stream.id);
                loud.percent = loud.percent.max(stream.volume.percent);
                loud.muted = loud.muted && stream.volume.muted;
            }
            None => apps.push((vec![stream.id], stream, stream.volume)),
        }
    }
    apps.into_iter()
        .map(|(streams, first, loudness)| {
            Ok(AppRow {
                streams,
                title: Text::new(first.app.clone()),
                icon: first
                    .icon
                    .clone()
                    .unwrap_or_else(|| "application-x-executable".to_owned()),
                volume: volume_row(loudness)?,
            })
        })
        .collect()
}

/// What the Sound page shows.
pub(crate) fn view(state: &SoundState) -> Result<Sound, ViewError> {
    let empty = Heard::default();
    let heard = state.heard.as_ref().unwrap_or(&empty);
    let tone = state.tone.map(|side| ToneRow {
        words: Text::new(match side {
            Side::Left => "Playing a test tone: left speaker",
            Side::Right => "Playing a test tone: right speaker",
        }),
        side,
    });
    Ok(Sound {
        waiting: state.heard.is_none(),
        outputs: rows(&heard.outputs, &heard.output, |d| {
            output_words(d, heard.laptop)
        })?,
        volume: heard.volume.map(volume_row).transpose()?,
        test: heard
            .output
            .as_ref()
            .map(|_| Text::new(if tone.is_some() { "Stop" } else { "Test" })),
        balance: heard.balance.filter(|_| tone.is_some()),
        tone,
        inputs: rows(&heard.inputs, &heard.input, |d| {
            input_words(d, heard.laptop)
        })?,
        input_volume: heard.input_volume.map(volume_row).transpose()?,
        level: heard.input.as_ref().map(|_| state.level),
        apps: apps(&heard.streams)?,
    })
}

/// The port to the sound server. The app's implementation is in `apps/settings/app`.
pub trait SoundPort {
    /// What the server says now.
    fn read(&self) -> Heard;
    /// Change it. A change that fails shows as one that did not happen at the next [`read`].
    ///
    /// [`read`]: SoundPort::read
    fn apply(&self, command: &SoundCommand);
}

/// A sound server in memory.
#[derive(Debug, Default)]
pub struct FakeSound {
    heard: RefCell<Heard>,
    tone: RefCell<Option<Side>>,
}

impl FakeSound {
    /// A server that says `heard`.
    pub fn new(heard: Heard) -> Self {
        Self {
            heard: RefCell::new(heard),
            tone: RefCell::new(None),
        }
    }

    /// The tone it is playing.
    pub fn tone(&self) -> Option<Side> {
        *self.tone.borrow()
    }
}

impl SoundPort for FakeSound {
    fn read(&self) -> Heard {
        self.heard.borrow().clone()
    }

    fn apply(&self, command: &SoundCommand) {
        let mut heard = self.heard.borrow_mut();
        let set = |loudness: &mut Option<Loudness>, percent: u8| {
            if let Some(l) = loudness {
                l.percent = percent;
            }
        };
        match command {
            SoundCommand::UseOutput(id) => heard.output = Some(id.clone()),
            SoundCommand::UseInput(id) => heard.input = Some(id.clone()),
            SoundCommand::Volume(percent, _) => set(&mut heard.volume, *percent),
            SoundCommand::ToggleMute => {
                if let Some(volume) = &mut heard.volume {
                    volume.muted = !volume.muted;
                }
            }
            SoundCommand::InputVolume(percent) => set(&mut heard.input_volume, *percent),
            SoundCommand::Balance(_, balance) => heard.balance = Some(*balance),
            SoundCommand::AppVolume(ids, percent) => {
                for stream in heard.streams.iter_mut().filter(|s| ids.contains(&s.id)) {
                    stream.volume.percent = *percent;
                }
            }
            SoundCommand::AppMute(ids, muted) => {
                for stream in heard.streams.iter_mut().filter(|s| ids.contains(&s.id)) {
                    stream.volume.muted = *muted;
                }
            }
            SoundCommand::PlayTone(side) => *self.tone.borrow_mut() = Some(*side),
            SoundCommand::StopTone => *self.tone.borrow_mut() = None,
        }
    }
}

#[cfg(test)]
mod tests;
