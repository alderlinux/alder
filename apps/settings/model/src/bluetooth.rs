//! The Bluetooth page (#417, `13m` to `13p`).
//!
//! Everything shown is BlueZ's account, with the sound server's for audio devices
//! ([`BluetoothHeard`]). What the page holds of its own is which device's page is open, the sheet
//! over the page and what did not work.

use alder_view::{IconName, Label, Text, ViewError};

/// BlueZ's handle of a device (its object path).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeviceId(pub String);

/// What a device is, from its class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Over the ears.
    Headphones,
    /// In the ears.
    Earbuds,
    /// A speaker.
    Speaker,
    /// A keyboard.
    Keyboard,
    /// A mouse.
    Mouse,
    /// A phone.
    Phone,
    /// Another computer.
    Computer,
    /// Anything else.
    Other,
}

impl Kind {
    const fn words(self) -> (&'static str, &'static str, &'static str) {
        // Its name in a list, in a sentence, and its glyph.
        match self {
            Self::Headphones => ("Headphones", "headphones", "headphones"),
            Self::Earbuds => ("Earbuds", "earbuds", "headphones"),
            Self::Speaker => ("Speaker", "speaker", "speaker"),
            Self::Keyboard => ("Keyboard", "keyboard", "keyboard"),
            Self::Mouse => ("Mouse", "mouse", "mouse"),
            Self::Phone => ("Phone", "phone", "smartphone"),
            Self::Computer => ("Computer", "computer", "laptop"),
            Self::Other => ("Device", "device", "bluetooth"),
        }
    }
}

/// What an audio device is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// Good sound, no microphone.
    Music,
    /// With the microphone.
    Calls,
}

/// A way of packing sound for the air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    /// Sony's.
    Ldac,
    /// AAC.
    Aac,
    /// Qualcomm's.
    Aptx,
    /// The one every device has.
    Sbc,
    /// LE Audio's.
    Lc3,
}

impl Codec {
    /// The codecs the page lists, in its order.
    pub const ALL: [Self; 5] = [Self::Ldac, Self::Aac, Self::Aptx, Self::Sbc, Self::Lc3];

    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ldac => "LDAC",
            Self::Aac => "AAC",
            Self::Aptx => "aptX",
            Self::Sbc => "SBC",
            Self::Lc3 => "LC3",
        }
    }
}

/// The sound server's account of an audio device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Audio {
    /// What it is used for now.
    pub used_for: Use,
    /// It has a microphone profile.
    pub takes_calls: bool,
    /// The codec music goes over now.
    pub in_use: Option<Codec>,
    /// The one asked for; none is Automatic.
    pub chosen: Option<Codec>,
    /// The ones both sides support.
    pub supported: Vec<Codec>,
}

/// A device BlueZ knows of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Its handle.
    pub id: DeviceId,
    /// Its name, or the one a person gave it.
    pub name: String,
    /// What it is.
    pub kind: Kind,
    /// Paired with this computer.
    pub paired: bool,
    /// Connected now.
    pub connected: bool,
    /// Percent, if it says.
    pub battery: Option<u8>,
    /// For an audio device that is connected.
    pub audio: Option<Audio>,
    /// It takes files.
    pub takes_files: bool,
}

/// The adapter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Adapter {
    /// This computer has none.
    #[default]
    Absent,
    /// Switched off.
    Off,
    /// On.
    On {
        /// The name other devices see.
        name: String,
    },
}

/// BlueZ's account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BluetoothHeard {
    /// The adapter.
    pub adapter: Adapter,
    /// Paired and found devices.
    pub devices: Vec<Device>,
}

/// What pairing asks of the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Nothing yet.
    Waiting,
    /// The same number must be on both; answered with Pair.
    Confirm(String),
    /// To be typed on the other device.
    Pin(String),
}

/// What the Bluetooth page asks to have done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BluetoothCommand {
    /// Turn the adapter on or off.
    Power(bool),
    /// Pair; answer with [`BluetoothEvent::PairEnded`].
    Pair(DeviceId),
    /// The number is the same.
    Confirm(DeviceId),
    /// Stop pairing.
    CancelPair(DeviceId),
    /// Connect.
    Connect(DeviceId),
    /// Disconnect.
    Disconnect(DeviceId),
    /// Remove the pairing.
    Forget(DeviceId),
    /// Give it a name.
    Rename(DeviceId, String),
    /// Music or calls.
    UseFor(DeviceId, Use),
    /// A codec, or Automatic.
    Codec(DeviceId, Option<Codec>),
    /// Ask for a file and send it.
    SendFile(DeviceId),
}

/// Something that happened on the Bluetooth page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BluetoothEvent {
    /// BlueZ's account: when the page opens, and after every change.
    Heard(BluetoothHeard),
    /// The switch.
    SetPower(bool),
    /// "Pair" on a found device.
    Pair(DeviceId),
    /// BlueZ's agent was asked something.
    Asks(DeviceId, Ask),
    /// "Pair" in the sheet: the number is the same.
    Confirm,
    /// The sheet was closed or Cancel pressed.
    Dismiss,
    /// How pairing ended: nothing is wrong, or why it did not happen.
    PairEnded(DeviceId, Option<String>),
    /// A device's row.
    Open(DeviceId),
    /// Back to the list.
    Back,
    /// "Connect" or "Disconnect".
    SetConnected(DeviceId, bool),
    /// "Forget".
    Forget(DeviceId),
    /// "Rename…".
    AskName,
    /// Rename, in the sheet.
    Rename(String),
    /// Music or calls.
    UseFor(DeviceId, Use),
    /// A codec row.
    SetCodec(DeviceId, Option<Codec>),
    /// "Send a file…".
    SendFile(DeviceId),
    /// Something did not work, or a line about a file that was sent.
    Notice(Option<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Over {
    Pairing {
        device: DeviceId,
        ask: Ask,
        confirmed: bool,
    },
    Naming(DeviceId),
}

/// The Bluetooth page's part of the app's state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BluetoothState {
    heard: Option<BluetoothHeard>,
    open: Option<DeviceId>,
    over: Option<Over>,
    notice: Option<String>,
}

impl BluetoothState {
    /// What BlueZ last said.
    pub fn heard(&self) -> Option<&BluetoothHeard> {
        self.heard.as_ref()
    }

    /// The device being paired with.
    pub fn pairing(&self) -> Option<&DeviceId> {
        match &self.over {
            Some(Over::Pairing { device, .. }) => Some(device),
            Some(Over::Naming(_)) | None => None,
        }
    }

    /// Leaving the page closes the sheet and goes back to the list. The app, which stops
    /// answering BlueZ's agent then, gives up a pairing still going on.
    pub(crate) fn leave(&mut self) {
        self.open = None;
        self.notice = None;
        self.over = None;
    }

    fn device(&self, id: &DeviceId) -> Option<&Device> {
        self.heard.as_ref()?.devices.iter().find(|d| &d.id == id)
    }

    fn paired(&self, id: &DeviceId) -> Option<&Device> {
        self.device(id).filter(|d| d.paired)
    }

    fn audio(&self, id: &DeviceId) -> Option<&Audio> {
        self.device(id)?.audio.as_ref()
    }
}

/// Where a file arriving from another device stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// Waiting for Accept or Decline.
    Offered,
    /// Arriving, with the bytes so far.
    Receiving(u64),
    /// Saved.
    Done,
    /// Stopped before the end.
    Failed,
}

/// The notification that says so (`13p`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileNotice {
    /// "Pixel 9 wants to send a file".
    pub title: String,
    /// The name, the size and where it goes.
    pub body: String,
    /// Keys and words of its buttons.
    pub actions: &'static [(&'static str, &'static str)],
    /// Percent arrived, while arriving.
    pub progress: Option<u8>,
}

/// Bytes as a person reads them.
fn megabytes(bytes: u64) -> u64 {
    bytes.saturating_add(500_000).saturating_div(1_000_000)
}

/// Words for a file called `name`, of `size` bytes, from the device called `from`.
pub fn file_notice(from: &str, name: &str, size: u64, arrival: Arrival) -> FileNotice {
    let large = |bytes: u64| match megabytes(bytes) {
        0 => format!("{} kB", bytes.div_ceil(1000)),
        many => format!("{many} MB"),
    };
    let (title, body, actions, progress): (_, _, &'static [_], _) = match arrival {
        Arrival::Offered => (
            format!("{from} wants to send a file"),
            format!("{name}, {}. It is saved to Downloads.", large(size)),
            &[("accept", "Accept"), ("decline", "Decline")],
            None,
        ),
        Arrival::Receiving(so_far) => (
            format!("Receiving from {from}"),
            format!("{name}, {} of {}.", megabytes(so_far), large(size)),
            &[("cancel", "Cancel")],
            u8::try_from(
                so_far
                    .min(size)
                    .saturating_mul(100)
                    .checked_div(size)
                    .unwrap_or(0),
            )
            .ok(),
        ),
        Arrival::Done => (
            format!("Received from {from}"),
            format!("{name} is in Downloads."),
            &[("show", "Show in Files")],
            None,
        ),
        Arrival::Failed => (
            format!("Not received from {from}"),
            format!("{name} did not arrive."),
            &[],
            None,
        ),
    };
    FileNotice {
        title,
        body,
        actions,
        progress,
    }
}

pub(crate) fn step(state: &mut BluetoothState, event: BluetoothEvent) -> Option<BluetoothCommand> {
    match event {
        BluetoothEvent::Heard(heard) => {
            state.heard = Some(heard);
            if let Some(id) = &state.open
                && state.paired(id).is_none()
            {
                state.open = None;
            }
            if let Some(Over::Naming(id)) = &state.over
                && state.paired(id).is_none()
            {
                state.over = None;
            }
            None
        }
        BluetoothEvent::SetPower(on) => {
            state.notice = None;
            Some(BluetoothCommand::Power(on))
        }
        BluetoothEvent::Pair(id) => {
            let device = state.device(&id)?;
            if device.paired || state.over.is_some() {
                return None;
            }
            state.notice = None;
            state.over = Some(Over::Pairing {
                device: id.clone(),
                ask: Ask::Waiting,
                confirmed: false,
            });
            Some(BluetoothCommand::Pair(id))
        }
        BluetoothEvent::Asks(id, asked) => match &mut state.over {
            Some(Over::Pairing {
                device,
                ask,
                confirmed,
            }) if *device == id => {
                *ask = asked;
                *confirmed = false;
                None
            }
            // Asked about something nobody here started: refused.
            Some(Over::Pairing { .. } | Over::Naming(_)) | None => {
                Some(BluetoothCommand::CancelPair(id))
            }
        },
        BluetoothEvent::Confirm => match &mut state.over {
            Some(Over::Pairing {
                device,
                ask: Ask::Confirm(_),
                confirmed,
            }) if !*confirmed => {
                *confirmed = true;
                Some(BluetoothCommand::Confirm(device.clone()))
            }
            Some(Over::Pairing { .. } | Over::Naming(_)) | None => None,
        },
        BluetoothEvent::Dismiss => match state.over.take() {
            Some(Over::Pairing { device, .. }) => Some(BluetoothCommand::CancelPair(device)),
            Some(Over::Naming(_)) | None => None,
        },
        BluetoothEvent::PairEnded(id, problem) => {
            // An answer about a pairing that was given up says nothing.
            if state.pairing() != Some(&id) {
                return None;
            }
            state.over = None;
            match problem {
                None => Some(BluetoothCommand::Connect(id)),
                Some(why) => {
                    let name = state.device(&id).map_or("the device", |d| d.name.as_str());
                    state.notice = Some(format!("Could not pair with {name}: {why}"));
                    None
                }
            }
        }
        BluetoothEvent::Open(id) => {
            if state.paired(&id).is_some() {
                state.notice = None;
                state.open = Some(id);
            }
            None
        }
        BluetoothEvent::Back => {
            state.open = None;
            state.notice = None;
            None
        }
        BluetoothEvent::SetConnected(id, on) => {
            let device = state.paired(&id)?;
            if device.connected == on {
                return None;
            }
            state.notice = None;
            Some(if on {
                BluetoothCommand::Connect(id)
            } else {
                BluetoothCommand::Disconnect(id)
            })
        }
        BluetoothEvent::Forget(id) => {
            state.paired(&id)?;
            state.open = None;
            Some(BluetoothCommand::Forget(id))
        }
        BluetoothEvent::AskName => {
            let id = state.open.clone()?;
            if state.over.is_none() {
                state.over = Some(Over::Naming(id));
            }
            None
        }
        BluetoothEvent::Rename(name) => {
            let Some(Over::Naming(id)) = &state.over else {
                return None;
            };
            let id = id.clone();
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            state.over = None;
            Some(BluetoothCommand::Rename(id, name.to_owned()))
        }
        BluetoothEvent::UseFor(id, used_for) => {
            let audio = state.audio(&id)?;
            if audio.used_for == used_for || (used_for == Use::Calls && !audio.takes_calls) {
                return None;
            }
            Some(BluetoothCommand::UseFor(id, used_for))
        }
        BluetoothEvent::SetCodec(id, codec) => {
            let audio = state.audio(&id)?;
            if codec.is_some_and(|c| !audio.supported.contains(&c)) || audio.chosen == codec {
                return None;
            }
            Some(BluetoothCommand::Codec(id, codec))
        }
        BluetoothEvent::SendFile(id) => {
            state.paired(&id).filter(|d| d.takes_files)?;
            state.notice = None;
            Some(BluetoothCommand::SendFile(id))
        }
        BluetoothEvent::Notice(notice) => {
            state.notice = notice;
            None
        }
    }
}

/// A row of "Your devices".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MineRow {
    /// The device.
    pub id: DeviceId,
    /// Its name.
    pub title: Text,
    /// "Connected · Music".
    pub detail: Text,
    /// Its glyph.
    pub icon: IconName,
    /// "72%", its glyph, and whether it is low.
    pub battery: Option<(Text, IconName, bool)>,
    /// What a screen reader hears.
    pub label: Label,
}

/// A row of "Nearby".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundRow {
    /// The device.
    pub id: DeviceId,
    /// Its name.
    pub title: Text,
    /// What it is.
    pub detail: Text,
    /// Its glyph.
    pub icon: IconName,
    /// What a screen reader hears on "Pair".
    pub label: Label,
}

/// The list page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overview {
    /// The switch; none without an adapter.
    pub power: Option<bool>,
    /// The line under "Bluetooth".
    pub line: Text,
    /// Paired devices.
    pub mine: Vec<MineRow>,
    /// Found ones; none while the adapter is off.
    pub nearby: Option<Vec<FoundRow>>,
    /// What did not work.
    pub notice: Option<Text>,
}

/// A codec row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodecRow {
    /// None is Automatic.
    pub codec: Option<Codec>,
    /// Its name.
    pub title: Text,
    /// The line under it.
    pub note: Option<Text>,
    /// The chosen one.
    pub chosen: bool,
    /// Both sides support it.
    pub supported: bool,
}

/// An audio device's sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listening {
    /// Music or calls.
    pub used_for: Use,
    /// Calls can be chosen.
    pub takes_calls: bool,
    /// "In use now: LDAC. …".
    pub line: Text,
    /// Automatic, then every codec.
    pub codecs: Vec<CodecRow>,
}

/// A device's own page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    /// The device.
    pub id: DeviceId,
    /// Its name.
    pub title: Text,
    /// "Connected · battery 72%".
    pub state: Text,
    /// Its glyph.
    pub icon: IconName,
    /// Connected now.
    pub connected: bool,
    /// "Send a file…" is offered.
    pub takes_files: bool,
    /// For audio.
    pub sound: Option<Listening>,
    /// What did not work.
    pub notice: Option<Text>,
}

/// The sheet, as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sheet {
    /// Pairing.
    Pair {
        /// "Pair with JBL Flip 6?".
        title: Text,
        /// What to do.
        lead: Text,
        /// The number or PIN, in large figures.
        figures: Option<Text>,
        /// The line at the foot.
        note: Text,
        /// There is a "Pair" button.
        confirm: bool,
    },
    /// A new name.
    Name {
        /// The name now.
        current: Text,
    },
}

/// The Bluetooth page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BluetoothView {
    /// The list, under any sheet.
    pub list: Overview,
    /// A page of one device, instead of the list.
    pub detail: Option<Detail>,
    /// Over the page.
    pub sheet: Option<Sheet>,
}

/// Under this a battery is drawn in the warning colour.
const LOW: u8 = 20;

fn battery(percent: u8) -> Result<(Text, IconName, bool), ViewError> {
    let icon = if percent > 60 {
        "battery-full"
    } else {
        "battery-medium"
    };
    Ok((
        Text::new(format!("{percent}%")),
        IconName::new(icon)?,
        percent <= LOW,
    ))
}

fn standing(device: &Device) -> String {
    match (device.connected, &device.audio) {
        (false, _) => "Not connected".to_owned(),
        (true, None) => "Connected".to_owned(),
        (true, Some(audio)) => match audio.used_for {
            Use::Music => "Connected · Music".to_owned(),
            Use::Calls => "Connected · Calls".to_owned(),
        },
    }
}

fn mine_row(device: &Device) -> Result<MineRow, ViewError> {
    let detail = standing(device);
    let battery = device.battery.map(battery).transpose()?;
    let said = device
        .battery
        .map(|p| format!(", battery {p}%"))
        .unwrap_or_default();
    Ok(MineRow {
        id: device.id.clone(),
        label: Label::new(format!("{}, {detail}{said}", device.name))?,
        title: Text::new(device.name.clone()),
        detail: Text::new(detail),
        icon: IconName::new(device.kind.words().2)?,
        battery,
    })
}

fn found_row(device: &Device) -> Result<FoundRow, ViewError> {
    let (kind, _, icon) = device.kind.words();
    Ok(FoundRow {
        id: device.id.clone(),
        label: Label::new(format!("Pair with {}", device.name))?,
        title: Text::new(device.name.clone()),
        detail: Text::new(kind),
        icon: IconName::new(icon)?,
    })
}

fn overview(state: &BluetoothState, heard: &BluetoothHeard) -> Result<Overview, ViewError> {
    let (power, line) = match &heard.adapter {
        Adapter::Absent => (
            None,
            "This computer has no Bluetooth. A USB adapter appears here when you plug one in."
                .to_owned(),
        ),
        Adapter::Off => (Some(false), "Off.".to_owned()),
        Adapter::On { name } => (
            Some(true),
            format!("Visible as “{name}” while this page is open."),
        ),
    };
    // Connected first, otherwise in the order heard.
    let mut devices: Vec<&Device> = heard.devices.iter().collect();
    devices.sort_by_key(|d| !d.connected);
    let on = power == Some(true);
    Ok(Overview {
        power,
        line: Text::new(line),
        mine: devices
            .iter()
            .filter(|d| d.paired)
            .map(|d| mine_row(d))
            .collect::<Result<_, _>>()?,
        nearby: on
            .then(|| {
                devices
                    .iter()
                    .filter(|d| !d.paired)
                    .map(|d| found_row(d))
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?,
        notice: state.notice.clone().map(Text::new),
    })
}

fn listening(audio: &Audio) -> Listening {
    let current = audio.in_use.map(Codec::name);
    let line = current.map_or_else(
        || "Automatic picks the best one both sides support.".to_owned(),
        |name| format!("In use now: {name}. Automatic picks the best one both sides support."),
    );
    let automatic = CodecRow {
        codec: None,
        title: Text::new("Automatic"),
        note: current
            .filter(|_| audio.chosen.is_none())
            .map(|name| Text::new(format!("Currently {name}"))),
        chosen: audio.chosen.is_none(),
        supported: true,
    };
    let rows = Codec::ALL.into_iter().map(|codec| {
        let supported = audio.supported.contains(&codec);
        let note = match (supported, codec) {
            (false, _) => Some("Not supported by this device"),
            (true, Codec::Sbc) => Some("Works everywhere; lowest quality"),
            (true, Codec::Ldac | Codec::Aac | Codec::Aptx | Codec::Lc3) => None,
        };
        CodecRow {
            codec: Some(codec),
            title: Text::new(codec.name()),
            note: note.map(Text::new),
            chosen: audio.chosen == Some(codec),
            supported,
        }
    });
    Listening {
        used_for: audio.used_for,
        takes_calls: audio.takes_calls,
        line: Text::new(line),
        codecs: std::iter::once(automatic).chain(rows).collect(),
    }
}

fn detail(state: &BluetoothState) -> Result<Option<Detail>, ViewError> {
    let Some(device) = state.open.as_ref().and_then(|id| state.paired(id)) else {
        return Ok(None);
    };
    let connected = if device.connected {
        "Connected"
    } else {
        "Not connected"
    };
    let line = device.battery.map_or_else(
        || connected.to_owned(),
        |p| format!("{connected} · battery {p}%"),
    );
    Ok(Some(Detail {
        id: device.id.clone(),
        title: Text::new(device.name.clone()),
        state: Text::new(line),
        icon: IconName::new(device.kind.words().2)?,
        connected: device.connected,
        takes_files: device.takes_files,
        sound: device.audio.as_ref().map(listening),
        notice: state.notice.clone().map(Text::new),
    }))
}

fn sheet(state: &BluetoothState) -> Option<Sheet> {
    match state.over.as_ref()? {
        Over::Naming(id) => Some(Sheet::Name {
            current: Text::new(state.device(id)?.name.clone()),
        }),
        Over::Pairing {
            device,
            ask,
            confirmed,
        } => {
            let device = state.device(device);
            let name = device.map_or("the device", |d| d.name.as_str());
            let kind = device.map_or("device", |d| d.kind.words().1);
            let (title, lead, figures, note, confirm) = match ask {
                Ask::Confirm(number) => (
                    format!("Pair with {name}?"),
                    format!("Check that this number is the same on the {kind}"),
                    Some(number.clone()),
                    if *confirmed {
                        format!("Waiting for the {kind}…")
                    } else {
                        "Pairing lets this computer connect to it again.".to_owned()
                    },
                    !*confirmed,
                ),
                Ask::Pin(pin) => (
                    format!("Pair with {name}"),
                    format!("Type this PIN on the {kind}, then press Enter"),
                    Some(pin.clone()),
                    format!("Waiting for the {kind}…"),
                    false,
                ),
                Ask::Waiting => (
                    format!("Pair with {name}"),
                    format!("Asking the {kind}"),
                    None,
                    format!("Waiting for the {kind}…"),
                    false,
                ),
            };
            Some(Sheet::Pair {
                title: Text::new(title),
                lead: Text::new(lead),
                figures: figures.map(Text::new),
                note: Text::new(note),
                confirm,
            })
        }
    }
}

pub(crate) fn view(state: &BluetoothState) -> Result<BluetoothView, ViewError> {
    let list = match &state.heard {
        Some(heard) => overview(state, heard)?,
        // Nothing heard yet: nothing is claimed about the machine.
        None => Overview {
            line: Text::new("Asking the Bluetooth service…"),
            ..overview(state, &BluetoothHeard::default())?
        },
    };
    Ok(BluetoothView {
        list,
        detail: detail(state)?,
        sheet: sheet(state),
    })
}

#[cfg(test)]
mod tests;
