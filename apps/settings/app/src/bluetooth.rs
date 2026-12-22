//! BlueZ for the Bluetooth page (#417): the adapter and its devices over the system bus, pairing
//! through an agent registered while the page shows, the sound server's account of audio devices
//! (`alder-system`), and files both ways through `bluez-obexd`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use alder_settings_model::bluetooth::{
    Adapter, Arrival, Ask, Audio, BluetoothCommand, BluetoothEvent, BluetoothHeard, Codec, Device,
    DeviceId, Kind, Use, file_notice,
};
use alder_system::bluetooth::Card;
use libadwaita::gio::{self, prelude::*};
use libadwaita::glib::{self, Variant, variant::ObjectPath};

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const OBEX: &str = "org.bluez.obex";
const TRANSFER: &str = "org.bluez.obex.Transfer1";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const NOTIFY: &str = "org.freedesktop.Notifications";
const NOTIFY_PATH: &str = "/org/freedesktop/Notifications";
const AGENT_PATH: &str = "/dev/alderlinux/Settings/BluetoothAgent";
const FILES_PATH: &str = "/dev/alderlinux/Settings/ObexAgent";
const TIMEOUT_MS: i32 = 5000;
/// Pairing waits for a person.
const PAIR_MS: i32 = 90_000;
const POLL: Duration = Duration::from_millis(700);

const AGENT_XML: &str = r#"<node><interface name="org.bluez.Agent1">
<method name="Release"/><method name="Cancel"/>
<method name="RequestPinCode"><arg type="o" direction="in"/><arg type="s" direction="out"/></method>
<method name="DisplayPinCode"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
<method name="RequestPasskey"><arg type="o" direction="in"/><arg type="u" direction="out"/></method>
<method name="DisplayPasskey"><arg type="o" direction="in"/><arg type="u" direction="in"/><arg type="q" direction="in"/></method>
<method name="RequestConfirmation"><arg type="o" direction="in"/><arg type="u" direction="in"/></method>
<method name="RequestAuthorization"><arg type="o" direction="in"/></method>
<method name="AuthorizeService"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
</interface></node>"#;

const FILES_XML: &str = r#"<node><interface name="org.bluez.obex.Agent1">
<method name="Release"/><method name="Cancel"/>
<method name="AuthorizePush"><arg type="o" direction="in"/><arg type="s" direction="out"/></method>
</interface></node>"#;

/// Hands an event back to the page.
pub type Answer = Rc<dyn Fn(BluetoothEvent)>;

type Props = HashMap<String, Variant>;
type Objects = Vec<(String, HashMap<String, Props>)>;

fn object(path: &str) -> Option<ObjectPath> {
    ObjectPath::try_from(path.to_owned()).ok()
}

fn string(props: &Props, key: &str) -> Option<String> {
    props.get(key)?.str().map(str::to_owned)
}

fn flag(props: &Props, key: &str) -> bool {
    props.get(key).and_then(Variant::get::<bool>) == Some(true)
}

/// The `a{oa{sa{sv}}}` of `GetManagedObjects`.
fn objects(reply: &Variant) -> Objects {
    let all = reply.child_value(0);
    (0..all.n_children())
        .filter_map(|i| {
            let entry = all.child_value(i);
            let path = entry.child_value(0).str()?.to_owned();
            let interfaces = entry.child_value(1);
            let interfaces = (0..interfaces.n_children())
                .filter_map(|j| {
                    let interface = interfaces.child_value(j);
                    let name = interface.child_value(0).str()?.to_owned();
                    Some((name, interface.child_value(1).get::<Props>()?))
                })
                .collect();
            Some((path, interfaces))
        })
        .collect()
}

fn kind(icon: &str) -> Kind {
    match icon {
        "audio-headset" | "audio-headphones" => Kind::Headphones,
        "audio-card" | "audio-speakers" => Kind::Speaker,
        "input-keyboard" => Kind::Keyboard,
        "input-mouse" | "input-tablet" => Kind::Mouse,
        "phone" => Kind::Phone,
        "computer" => Kind::Computer,
        _ => Kind::Other,
    }
}

/// PipeWire's word for a codec.
fn codec(word: &str) -> Option<Codec> {
    let word = word.to_ascii_lowercase();
    [
        ("ldac", Codec::Ldac),
        ("aac", Codec::Aac),
        ("aptx", Codec::Aptx),
        ("sbc", Codec::Sbc),
        ("lc3", Codec::Lc3),
    ]
    .into_iter()
    .find(|(start, _)| word.starts_with(start))
    .map(|(_, codec)| codec)
}

const MUSIC: &str = "a2dp-sink";
const CALLS: &str = "headset-head-unit";

/// The codec a music profile is for: its suffix, or what its description says.
fn profile_codec(name: &str, description: &str) -> Option<Codec> {
    let rest = name.strip_prefix(MUSIC)?;
    rest.strip_prefix('-').map_or_else(
        || {
            description
                .split_once("codec ")
                .and_then(|(_, after)| codec(after.trim_end_matches(')')))
        },
        codec,
    )
}

fn audio(card: &Card) -> Option<Audio> {
    let music = |name: &str| name.starts_with(MUSIC);
    let mut supported: Vec<Codec> = card
        .profiles
        .iter()
        .filter(|p| p.available)
        .filter_map(|p| profile_codec(&p.name, &p.description))
        .collect();
    let in_use = card
        .codec
        .as_deref()
        .and_then(codec)
        .filter(|_| music(&card.active));
    supported.extend(in_use.filter(|codec| !supported.contains(codec)));
    if supported.is_empty() {
        return None;
    }
    Some(Audio {
        used_for: if card.active.starts_with(CALLS) {
            Use::Calls
        } else {
            Use::Music
        },
        takes_calls: card
            .profiles
            .iter()
            .any(|p| p.available && p.name.starts_with(CALLS)),
        in_use,
        chosen: card
            .active
            .strip_prefix(MUSIC)
            .and_then(|rest| rest.strip_prefix('-'))
            .and_then(codec),
        supported,
    })
}

/// The profile that does what was asked, among the card's own.
fn profile_for(card: &Card, used_for: Use, wanted: Option<Codec>) -> Option<&str> {
    let available = || card.profiles.iter().filter(|p| p.available);
    let exactly = |name: &str| available().find(|p| p.name == name);
    let found = match (used_for, wanted) {
        (Use::Calls, _) => {
            exactly(CALLS).or_else(|| available().find(|p| p.name.starts_with(CALLS)))
        }
        (Use::Music, None) => exactly(MUSIC),
        // Its own profile, or the automatic one when that is already this codec.
        (Use::Music, Some(wanted)) => available()
            .find(|p| p.name != MUSIC && profile_codec(&p.name, &p.description) == Some(wanted))
            .or_else(|| {
                exactly(MUSIC).filter(|p| profile_codec(&p.name, &p.description) == Some(wanted))
            }),
    };
    found.map(|p| p.name.as_str())
}

/// `482913` as the mockup writes it.
fn grouped(passkey: u32) -> String {
    format!(
        "{:03} {:03}",
        passkey.checked_div(1000).unwrap_or(0),
        passkey % 1000
    )
}

/// The first name in `folder` that is free: `a.txt`, `a (2).txt`.
fn free_name(folder: &Path, name: &str) -> PathBuf {
    // The sender chose the name; only its last part is used.
    let name = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_owned();
    let (stem, dot) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem.to_owned(), format!(".{extension}")),
        _ => (name.clone(), String::new()),
    };
    std::iter::once(name)
        .chain((2..1000).map(|n| format!("{stem} ({n}){dot}")))
        .map(|candidate| folder.join(candidate))
        .find(|path| path.symlink_metadata().is_err())
        .unwrap_or_else(|| folder.join(stem))
}

/// A file on its way in.
struct Incoming {
    transfer: String,
    from: String,
    name: String,
    size: u64,
    path: PathBuf,
    notification: u32,
    /// Held until Accept or Decline.
    asked: Option<gio::DBusMethodInvocation>,
}

struct Inner {
    system: gio::DBusConnection,
    session: Option<gio::DBusConnection>,
    answer: Answer,
    /// The device being paired, and what BlueZ waits to hear about it.
    pairing: RefCell<Option<String>>,
    asked: RefCell<Option<gio::DBusMethodInvocation>>,
    agent: RefCell<Option<gio::RegistrationId>>,
    files_agent: RefCell<Option<gio::RegistrationId>>,
    /// The adapter in use and whether it was visible before the page opened.
    looking: RefCell<Option<(String, bool)>>,
    incoming: RefCell<Option<Incoming>>,
    watching: Cell<bool>,
}

/// The machine's Bluetooth.
#[derive(Clone)]
pub struct Machine(Rc<Inner>);

fn call_on(
    bus: &gio::DBusConnection,
    dest: &str,
    path: &str,
    iface: &str,
    method: &str,
    args: Option<&Variant>,
) -> Result<Variant, glib::Error> {
    bus.call_sync(
        Some(dest),
        path,
        iface,
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        TIMEOUT_MS,
        gio::Cancellable::NONE,
    )
}

/// A call that takes as long as it takes, answered on the main loop.
fn later(
    bus: &gio::DBusConnection,
    (dest, path, iface, method): (&str, &str, &str, &str),
    args: Option<&Variant>,
    timeout: i32,
    then: impl FnOnce(Result<Variant, glib::Error>) + 'static,
) {
    bus.call(
        Some(dest),
        path,
        iface,
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        timeout,
        gio::Cancellable::NONE,
        then,
    );
}

/// BlueZ's words for a failure, without the D-Bus name in front of them.
fn words(error: &glib::Error) -> String {
    let said = error.message();
    let said = said.rsplit(':').next().unwrap_or(said).trim();
    match said {
        "br-connection-page-timeout" | "Page Timeout" => "it did not answer.".to_owned(),
        "br-connection-profile-unavailable" => {
            "it offers nothing this computer can use.".to_owned()
        }
        "Authentication Failed" | "Authentication Rejected" => "it refused.".to_owned(),
        "Authentication Canceled" => "it was cancelled.".to_owned(),
        "Authentication Timeout" => "it took too long.".to_owned(),
        other => other.to_owned(),
    }
}

impl Machine {
    /// The system bus, if there is one.
    pub fn connect(answer: Answer) -> Option<Self> {
        let system = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok()?;
        let session = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok();
        let machine = Self(Rc::new(Inner {
            system,
            session,
            answer,
            pairing: RefCell::default(),
            asked: RefCell::default(),
            agent: RefCell::default(),
            files_agent: RefCell::default(),
            looking: RefCell::default(),
            incoming: RefCell::default(),
            watching: Cell::new(false),
        }));
        machine.hear_buttons();
        Some(machine)
    }

    /// Calls `changed` whenever BlueZ adds, removes or changes something. Once.
    pub fn watch(&self, changed: impl Fn() + Clone + 'static) {
        if self.0.watching.replace(true) {
            return;
        }
        for (iface, member) in [
            (PROPS, "PropertiesChanged"),
            ("org.freedesktop.DBus.ObjectManager", "InterfacesAdded"),
            ("org.freedesktop.DBus.ObjectManager", "InterfacesRemoved"),
        ] {
            let changed = changed.clone();
            let id = self.0.system.subscribe_to_signal(
                Some(BLUEZ),
                Some(iface),
                Some(member),
                None,
                None,
                gio::DBusSignalFlags::NONE,
                move |_| changed(),
            );
            // Held for the life of the process.
            std::mem::forget(id);
        }
    }

    /// Everything BlueZ has; none when it did not answer in time. No service is an empty
    /// account.
    fn managed(&self) -> Option<Objects> {
        let reply = call_on(
            &self.0.system,
            BLUEZ,
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
            None,
        );
        match reply {
            Ok(reply) => Some(objects(&reply)),
            Err(error)
                if error.matches(gio::DBusError::ServiceUnknown)
                    || error.matches(gio::DBusError::NameHasNoOwner) =>
            {
                Some(Objects::new())
            }
            Err(error) => {
                tracing::debug!(%error, "BlueZ did not answer");
                None
            }
        }
    }

    fn objects(&self) -> Objects {
        self.managed().unwrap_or_default()
    }

    fn adapter(&self) -> Option<(String, Props)> {
        let mut adapters: Vec<_> = self
            .objects()
            .into_iter()
            .filter_map(|(path, mut all)| Some((path, all.remove(ADAPTER)?)))
            .collect();
        adapters.sort_by(|a, b| a.0.cmp(&b.0));
        adapters.into_iter().next()
    }

    /// BlueZ's account, with the sound server's for connected audio devices.
    pub fn read(&self) -> Option<BluetoothHeard> {
        let objects = self.managed()?;
        let mut adapters: Vec<(&String, &Props)> = objects
            .iter()
            .filter_map(|(path, all)| Some((path, all.get(ADAPTER)?)))
            .collect();
        adapters.sort_by_key(|(path, _)| *path);
        let adapter = match adapters.first() {
            None => Adapter::Absent,
            Some((_, props)) if !flag(props, "Powered") => Adapter::Off,
            Some((_, props)) => Adapter::On {
                name: string(props, "Alias").unwrap_or_default(),
            },
        };
        let heard_sound = objects.iter().any(|(_, all)| {
            all.get(DEVICE).is_some_and(|d| {
                flag(d, "Connected") && string(d, "Icon").is_some_and(|i| i.starts_with("audio"))
            })
        });
        let cards = if heard_sound {
            alder_system::bluetooth::read()
        } else {
            Vec::new()
        };
        let mut devices: Vec<Device> = objects
            .iter()
            .filter_map(|(path, all)| {
                let props = all.get(DEVICE)?;
                let paired = flag(props, "Paired");
                // A found device that has not said its name is an address: not worth a row.
                if !paired && !props.contains_key("Name") {
                    return None;
                }
                let connected = flag(props, "Connected");
                let address = string(props, "Address").unwrap_or_default();
                Some(Device {
                    id: DeviceId(path.clone()),
                    name: string(props, "Alias").unwrap_or_else(|| address.clone()),
                    kind: kind(&string(props, "Icon").unwrap_or_default()),
                    paired,
                    connected,
                    battery: all
                        .get("org.bluez.Battery1")
                        .and_then(|b| b.get("Percentage"))
                        .and_then(Variant::get::<u8>),
                    audio: cards
                        .iter()
                        .filter(|_| connected)
                        .find(|c| c.address == address)
                        .and_then(audio),
                    // Object Push.
                    takes_files: props
                        .get("UUIDs")
                        .and_then(Variant::get::<Vec<String>>)
                        .is_some_and(|all| all.iter().any(|u| u.starts_with("00001105-"))),
                })
            })
            .collect();
        // BlueZ's order says nothing and moves.
        devices.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        Some(BluetoothHeard { adapter, devices })
    }

    fn set(&self, path: &str, iface: &str, name: &str, value: &Variant) {
        if let Err(error) = call_on(
            &self.0.system,
            BLUEZ,
            path,
            PROPS,
            "Set",
            Some(&(iface, name, value).to_variant()),
        ) {
            tracing::warn!(%error, name, "cannot set");
            self.say(format!("That did not work: {}", words(&error)));
        }
    }

    fn say(&self, notice: String) {
        (self.0.answer)(BluetoothEvent::Notice(Some(notice)));
    }

    fn register(
        &self,
        bus: &gio::DBusConnection,
        xml: &str,
        path: &str,
        serve: impl Fn(&Machine, &str, &Variant, gio::DBusMethodInvocation) + 'static,
    ) -> Option<gio::RegistrationId> {
        let interface = gio::DBusNodeInfo::for_xml(xml)
            .ok()?
            .interfaces()
            .first()?
            .clone();
        let weak = Rc::downgrade(&self.0);
        bus.register_object(path, &interface)
            .method_call(move |_, _, _, _, method, params, invocation| {
                if let Some(inner) = weak.upgrade() {
                    serve(&Machine(inner), method, &params, invocation);
                }
            })
            .build()
            .map_err(|error| tracing::warn!(%error, path, "cannot register an agent"))
            .ok()
    }

    /// While the page shows: visible, looking for devices, answering pairing and offered files.
    /// Safe to call again, as after the adapter is switched on.
    pub fn look(&self) {
        if self.0.agent.borrow().is_none() {
            let id = self.register(&self.0.system, AGENT_XML, AGENT_PATH, Self::agent);
            *self.0.agent.borrow_mut() = id;
            if let Some(path) = object(AGENT_PATH) {
                for (method, args) in [
                    (
                        "RegisterAgent",
                        (path.clone(), "KeyboardDisplay").to_variant(),
                    ),
                    ("RequestDefaultAgent", (path,).to_variant()),
                ] {
                    if let Err(error) = call_on(
                        &self.0.system,
                        BLUEZ,
                        "/org/bluez",
                        "org.bluez.AgentManager1",
                        method,
                        Some(&args),
                    ) {
                        tracing::warn!(%error, method, "no pairing agent");
                    }
                }
            }
        }
        self.take_files();
        let Some((path, props)) = self.adapter() else {
            return;
        };
        if !flag(&props, "Powered") {
            return;
        }
        let before = self
            .0
            .looking
            .borrow()
            .as_ref()
            .map(|(_, visible)| *visible);
        *self.0.looking.borrow_mut() = Some((
            path.clone(),
            before.unwrap_or_else(|| flag(&props, "Discoverable")),
        ));
        if !flag(&props, "Discoverable") {
            self.set(&path, ADAPTER, "Discoverable", &true.to_variant());
        }
        if !flag(&props, "Discovering") {
            // "Already in progress" is no failure.
            if let Err(error) = call_on(
                &self.0.system,
                BLUEZ,
                &path,
                ADAPTER,
                "StartDiscovery",
                None,
            ) {
                tracing::debug!(%error, "discovery");
            }
        }
    }

    /// The page was left.
    pub fn stop_looking(&self) {
        self.give_up();
        if let Some((path, visible)) = self.0.looking.borrow_mut().take() {
            if let Err(error) =
                call_on(&self.0.system, BLUEZ, &path, ADAPTER, "StopDiscovery", None)
            {
                tracing::debug!(%error, "discovery");
            }
            if !visible {
                self.set(&path, ADAPTER, "Discoverable", &false.to_variant());
            }
        }
        if let Some(id) = self.0.agent.borrow_mut().take() {
            if let Some(path) = object(AGENT_PATH)
                && let Err(error) = call_on(
                    &self.0.system,
                    BLUEZ,
                    "/org/bluez",
                    "org.bluez.AgentManager1",
                    "UnregisterAgent",
                    Some(&(path,).to_variant()),
                )
            {
                tracing::debug!(%error, "the pairing agent");
            }
            if let Err(error) = self.0.system.unregister_object(id) {
                tracing::debug!(%error, "the pairing agent");
            }
        }
        self.stop_taking_files();
    }

    /// Answers a question BlueZ still waits on, when nobody will.
    fn drop_question(&self) {
        if let Some(invocation) = self.0.asked.borrow_mut().take() {
            invocation.return_dbus_error("org.bluez.Error.Rejected", "refused");
        }
    }

    /// Refuses what BlueZ waits for and stops the pairing under way.
    fn give_up(&self) {
        self.drop_question();
        if let Some(path) = self.0.pairing.borrow_mut().take()
            && let Err(error) = call_on(&self.0.system, BLUEZ, &path, DEVICE, "CancelPairing", None)
        {
            tracing::debug!(%error, "cancel pairing");
        }
    }

    /// `org.bluez.Agent1`.
    fn agent(&self, method: &str, params: &Variant, invocation: gio::DBusMethodInvocation) {
        let Some(device) = (params.n_children() > 0)
            .then(|| params.child_value(0).str().map(str::to_owned))
            .flatten()
        else {
            // Release and Cancel.
            self.0.asked.borrow_mut().take();
            invocation.return_value(None);
            return;
        };
        let ask = |ask: Ask| (self.0.answer)(BluetoothEvent::Asks(DeviceId(device.clone()), ask));
        let second = || (params.n_children() > 1).then(|| params.child_value(1));
        let ours = self.0.pairing.borrow().as_deref() == Some(device.as_str());
        match method {
            "RequestConfirmation" => {
                let number = second().and_then(|v| v.get::<u32>()).unwrap_or(0);
                *self.0.asked.borrow_mut() = Some(invocation);
                ask(Ask::Confirm(grouped(number)));
                // Something nobody here started is refused at once.
                if !ours && let Some(invocation) = self.0.asked.borrow_mut().take() {
                    invocation.return_dbus_error("org.bluez.Error.Rejected", "not asked for");
                }
            }
            "DisplayPasskey" if ours => {
                let number = second().and_then(|v| v.get::<u32>()).unwrap_or(0);
                invocation.return_value(None);
                ask(Ask::Pin(format!("{number:06}")));
            }
            "DisplayPinCode" if ours => {
                let pin = second()
                    .and_then(|v| v.str().map(str::to_owned))
                    .unwrap_or_default();
                invocation.return_value(None);
                ask(Ask::Pin(pin));
            }
            // An old keyboard: this side chooses the PIN and the person types it there.
            "RequestPinCode" if ours => {
                let pin = format!("{:04}", glib::random_int_range(0, 10_000));
                invocation.return_value(Some(&(pin.clone(),).to_variant()));
                ask(Ask::Pin(pin));
            }
            "RequestPasskey" if ours => {
                let number = u32::try_from(glib::random_int_range(0, 1_000_000)).unwrap_or(0);
                invocation.return_value(Some(&(number,).to_variant()));
                ask(Ask::Pin(format!("{number:06}")));
            }
            "RequestAuthorization" | "AuthorizeService" if ours => invocation.return_value(None),
            _ => invocation.return_dbus_error("org.bluez.Error.Rejected", "not asked for"),
        }
    }

    fn pair(&self, device: &DeviceId) {
        *self.0.pairing.borrow_mut() = Some(device.0.clone());
        let weak = Rc::downgrade(&self.0);
        let device = device.clone();
        let path = device.0.clone();
        later(
            &self.0.system,
            (BLUEZ, &path, DEVICE, "Pair"),
            None,
            PAIR_MS,
            move |result| {
                let Some(machine) = weak.upgrade().map(Machine) else {
                    return;
                };
                // Given up meanwhile: there is nobody to tell.
                if machine.0.pairing.borrow().as_deref() != Some(device.0.as_str()) {
                    return;
                }
                machine.0.pairing.borrow_mut().take();
                machine.drop_question();
                let problem = match result {
                    Ok(_) => {
                        machine.set(&device.0, DEVICE, "Trusted", &true.to_variant());
                        None
                    }
                    Err(error) => Some(words(&error)),
                };
                (machine.0.answer)(BluetoothEvent::PairEnded(device, problem));
            },
        );
    }

    fn device_call(&self, device: &DeviceId, method: &'static str, failed: &'static str) {
        let weak = Rc::downgrade(&self.0);
        later(
            &self.0.system,
            (BLUEZ, &device.0, DEVICE, method),
            None,
            PAIR_MS,
            move |result| {
                if let Err(error) = result
                    && let Some(machine) = weak.upgrade().map(Machine)
                {
                    machine.say(format!("{failed}: {}", words(&error)));
                }
            },
        );
    }

    fn property(&self, device: &DeviceId, name: &str) -> Option<String> {
        let reply = call_on(
            &self.0.system,
            BLUEZ,
            &device.0,
            PROPS,
            "Get",
            Some(&(DEVICE, name).to_variant()),
        )
        .ok()?;
        reply.child_value(0).as_variant()?.str().map(str::to_owned)
    }

    fn profile(&self, device: &DeviceId, used_for: Use, wanted: Option<Codec>) {
        let Some(address) = self.property(device, "Address") else {
            return;
        };
        let cards = alder_system::bluetooth::read();
        let Some(card) = cards.iter().find(|c| c.address == address) else {
            return;
        };
        if !profile_for(card, used_for, wanted)
            .is_some_and(|profile| alder_system::bluetooth::set_profile(&card.name, profile))
        {
            self.say("The sound server did not change it.".to_owned());
        }
    }

    /// Carries out a command other than [`BluetoothCommand::SendFile`], which needs a file.
    pub fn run(&self, command: &BluetoothCommand) {
        match command {
            BluetoothCommand::Power(on) => {
                if let Some((path, _)) = self.adapter() {
                    self.set(&path, ADAPTER, "Powered", &on.to_variant());
                }
            }
            BluetoothCommand::Pair(device) => self.pair(device),
            BluetoothCommand::Confirm(_) => {
                if let Some(invocation) = self.0.asked.borrow_mut().take() {
                    invocation.return_value(None);
                }
            }
            BluetoothCommand::CancelPair(device) => {
                // Only the pairing under way; a stranger's request was refused when it came.
                if self.0.pairing.borrow().as_deref() == Some(device.0.as_str()) {
                    self.give_up();
                }
            }
            BluetoothCommand::Connect(device) => {
                self.device_call(device, "Connect", "Could not connect");
            }
            BluetoothCommand::Disconnect(device) => {
                self.device_call(device, "Disconnect", "Could not disconnect");
            }
            BluetoothCommand::Forget(device) => {
                if let (Some((adapter, _)), Some(path)) = (self.adapter(), object(&device.0))
                    && let Err(error) = call_on(
                        &self.0.system,
                        BLUEZ,
                        &adapter,
                        ADAPTER,
                        "RemoveDevice",
                        Some(&(path,).to_variant()),
                    )
                {
                    self.say(format!("Could not forget it: {}", words(&error)));
                }
            }
            BluetoothCommand::Rename(device, name) => {
                self.set(&device.0, DEVICE, "Alias", &name.to_variant());
            }
            BluetoothCommand::UseFor(device, used_for) => self.profile(device, *used_for, None),
            BluetoothCommand::Codec(device, wanted) => self.profile(device, Use::Music, *wanted),
            BluetoothCommand::SendFile(_) => {}
        }
    }

    /// Sends `file` to the device and says how it went.
    pub fn send(&self, device: &DeviceId, file: &Path) {
        let (Some(session), Some(address), Some(file)) = (
            self.0.session.clone(),
            self.property(device, "Address"),
            file.to_str().map(str::to_owned),
        ) else {
            self.say("The file could not be sent.".to_owned());
            return;
        };
        let to = self
            .property(device, "Alias")
            .unwrap_or_else(|| address.clone());
        let name = Path::new(&file)
            .file_name()
            .map_or_else(|| file.clone(), |n| n.to_string_lossy().into_owned());
        self.say(format!("Sending {name} to {to}…"));
        let options: HashMap<String, Variant> =
            HashMap::from([("Target".to_owned(), "opp".to_variant())]);
        let weak = Rc::downgrade(&self.0);
        let bus = session.clone();
        later(
            &session,
            (
                OBEX,
                "/org/bluez/obex",
                "org.bluez.obex.Client1",
                "CreateSession",
            ),
            Some(&(address, options).to_variant()),
            PAIR_MS,
            move |result| {
                let Some(machine) = weak.upgrade().map(Machine) else {
                    return;
                };
                let failed =
                    |error: &glib::Error| format!("{name} was not sent to {to}: {}", words(error));
                let opened = result.and_then(|reply| {
                    let path = reply
                        .child_value(0)
                        .str()
                        .map(str::to_owned)
                        .unwrap_or_default();
                    let sent = call_on(
                        &bus,
                        OBEX,
                        &path,
                        "org.bluez.obex.ObjectPush1",
                        "SendFile",
                        Some(&(file.clone(),).to_variant()),
                    )?;
                    let transfer = sent
                        .child_value(0)
                        .str()
                        .map(str::to_owned)
                        .unwrap_or_default();
                    Ok((path, transfer))
                });
                match opened {
                    Err(error) => machine.say(failed(&error)),
                    Ok((path, transfer)) => {
                        machine.follow_sent(path, transfer, name.clone(), to.clone())
                    }
                }
            },
        );
    }

    fn transfer_props(&self, path: &str) -> Option<Props> {
        let bus = self.0.session.as_ref()?;
        let reply = call_on(
            bus,
            OBEX,
            path,
            PROPS,
            "GetAll",
            Some(&(TRANSFER,).to_variant()),
        )
        .ok()?;
        reply.child_value(0).get::<Props>()
    }

    fn follow_sent(&self, session: String, transfer: String, name: String, to: String) {
        let weak = Rc::downgrade(&self.0);
        glib::timeout_add_local(POLL, move || {
            let Some(machine) = weak.upgrade().map(Machine) else {
                return glib::ControlFlow::Break;
            };
            let status = machine
                .transfer_props(&transfer)
                .and_then(|p| string(&p, "Status"));
            let said = match status.as_deref() {
                Some("queued" | "active" | "suspended") => return glib::ControlFlow::Continue,
                // A finished transfer is removed at once, so no status is the usual end.
                Some("error") => format!("{name} was not sent to {to}."),
                Some(_) | None => format!("{name} was sent to {to}."),
            };
            machine.say(said);
            if let (Some(bus), Some(path)) = (&machine.0.session, object(&session))
                && let Err(error) = call_on(
                    bus,
                    OBEX,
                    "/org/bluez/obex",
                    "org.bluez.obex.Client1",
                    "RemoveSession",
                    Some(&(path,).to_variant()),
                )
            {
                tracing::debug!(%error, "the transfer session");
            }
            glib::ControlFlow::Break
        });
    }

    fn take_files(&self) {
        let Some(bus) = self.0.session.clone() else {
            return;
        };
        if self.0.files_agent.borrow().is_some() {
            return;
        }
        let id = self.register(&bus, FILES_XML, FILES_PATH, Self::files_agent);
        *self.0.files_agent.borrow_mut() = id;
        if let Some(path) = object(FILES_PATH) {
            later(
                &bus,
                (
                    OBEX,
                    "/org/bluez/obex",
                    "org.bluez.obex.AgentManager1",
                    "RegisterAgent",
                ),
                Some(&(path,).to_variant()),
                TIMEOUT_MS,
                |result| {
                    if let Err(error) = result {
                        // Plasma's Bluetooth service holds the one agent obexd allows, and
                        // receives files itself.
                        tracing::debug!(%error, "files from other devices are not ours to take");
                    }
                },
            );
        }
    }

    fn stop_taking_files(&self) {
        // A file on its way keeps arriving; the agent stays until it has.
        if self.0.incoming.borrow().is_some() {
            return;
        }
        let (Some(bus), Some(id)) = (&self.0.session, self.0.files_agent.borrow_mut().take())
        else {
            return;
        };
        if let Some(path) = object(FILES_PATH)
            && let Err(error) = call_on(
                bus,
                OBEX,
                "/org/bluez/obex",
                "org.bluez.obex.AgentManager1",
                "UnregisterAgent",
                Some(&(path,).to_variant()),
            )
        {
            tracing::debug!(%error, "the file agent");
        }
        if let Err(error) = bus.unregister_object(id) {
            tracing::debug!(%error, "the file agent");
        }
    }

    /// `org.bluez.obex.Agent1`.
    fn files_agent(&self, method: &str, params: &Variant, invocation: gio::DBusMethodInvocation) {
        if method != "AuthorizePush" {
            if method == "Cancel" {
                self.end(Arrival::Failed);
            }
            invocation.return_value(None);
            return;
        }
        let transfer = params
            .child_value(0)
            .str()
            .map(str::to_owned)
            .unwrap_or_default();
        let props = self.transfer_props(&transfer).unwrap_or_default();
        let folder = glib::user_special_dir(glib::UserDirectory::Downloads);
        let (Some(folder), None) = (folder, self.0.incoming.borrow().as_ref()) else {
            // One at a time.
            invocation.return_dbus_error("org.bluez.obex.Error.Rejected", "busy");
            return;
        };
        let name = string(&props, "Name").unwrap_or_else(|| "file".to_owned());
        let path = free_name(&folder, &name);
        let incoming = Incoming {
            from: self.sender(&props),
            name: path
                .file_name()
                .map_or(name, |n| n.to_string_lossy().into_owned()),
            size: props.get("Size").and_then(Variant::get::<u64>).unwrap_or(0),
            transfer,
            path,
            notification: 0,
            asked: Some(invocation),
        };
        *self.0.incoming.borrow_mut() = Some(incoming);
        self.tell(Arrival::Offered);
    }

    /// The name of the device a transfer's session is with.
    fn sender(&self, transfer: &Props) -> String {
        let address = self.0.session.as_ref().and_then(|bus| {
            let session = string(transfer, "Session")?;
            let reply = call_on(
                bus,
                OBEX,
                &session,
                PROPS,
                "Get",
                Some(&("org.bluez.obex.Session1", "Destination").to_variant()),
            )
            .ok()?;
            reply.child_value(0).as_variant()?.str().map(str::to_owned)
        });
        address
            .and_then(|address| {
                self.objects().into_iter().find_map(|(_, all)| {
                    let device = all.get(DEVICE)?;
                    (string(device, "Address").as_deref() == Some(address.as_str()))
                        .then(|| string(device, "Alias"))
                        .flatten()
                })
            })
            .unwrap_or_else(|| "A device".to_owned())
    }

    /// Puts up or replaces the notification of the arriving file.
    fn tell(&self, arrival: Arrival) {
        let (Some(bus), Some(incoming)) = (
            &self.0.session,
            self.0
                .incoming
                .borrow()
                .as_ref()
                .map(|i| (i.from.clone(), i.name.clone(), i.size, i.notification)),
        ) else {
            return;
        };
        let (from, name, size, replaces) = incoming;
        let notice = file_notice(&from, &name, size, arrival);
        let actions: Vec<&str> = notice
            .actions
            .iter()
            .flat_map(|(key, word)| [*key, *word])
            .collect();
        let mut hints: HashMap<String, Variant> = HashMap::from([(
            "desktop-entry".to_owned(),
            "dev.alderlinux.Settings".to_variant(),
        )]);
        if let Some(percent) = notice.progress {
            hints.insert("value".to_owned(), i32::from(percent).to_variant());
        }
        if arrival == Arrival::Offered {
            // It waits for an answer.
            hints.insert("urgency".to_owned(), 2_u8.to_variant());
        }
        let args = (
            "Settings",
            replaces,
            "dev.alderlinux.Settings",
            notice.title,
            notice.body,
            actions,
            hints,
            -1_i32,
        )
            .to_variant();
        match call_on(bus, NOTIFY, NOTIFY_PATH, NOTIFY, "Notify", Some(&args)) {
            Ok(reply) => {
                if let Some(incoming) = self.0.incoming.borrow_mut().as_mut() {
                    incoming.notification = reply.child_value(0).get::<u32>().unwrap_or(0);
                }
            }
            Err(error) => tracing::warn!(%error, "cannot notify"),
        }
    }

    /// The last word on the arriving file.
    fn end(&self, arrival: Arrival) {
        self.tell(arrival);
        let Some(incoming) = self.0.incoming.borrow_mut().take() else {
            return;
        };
        if let Some(invocation) = incoming.asked {
            invocation.return_dbus_error("org.bluez.obex.Error.Rejected", "declined");
        }
        if arrival == Arrival::Done {
            // Kept for "Show in Files".
            RECEIVED.with(|r| *r.borrow_mut() = Some((incoming.notification, incoming.path)));
        }
        if self.0.looking.borrow().is_none() {
            self.stop_taking_files();
        }
    }

    fn accept(&self) {
        let Some((invocation, path)) = self.0.incoming.borrow_mut().as_mut().and_then(|i| {
            let invocation = i.asked.take()?;
            Some((invocation, i.path.clone()))
        }) else {
            return;
        };
        invocation.return_value(Some(&(path.to_string_lossy().into_owned(),).to_variant()));
        self.tell(Arrival::Receiving(0));
        let weak = Rc::downgrade(&self.0);
        let mut last = 0;
        glib::timeout_add_local(POLL, move || {
            let Some(machine) = weak.upgrade().map(Machine) else {
                return glib::ControlFlow::Break;
            };
            let Some((transfer, path, size)) = machine
                .0
                .incoming
                .borrow()
                .as_ref()
                .map(|i| (i.transfer.clone(), i.path.clone(), i.size))
            else {
                return glib::ControlFlow::Break;
            };
            let props = machine.transfer_props(&transfer);
            match props.as_ref().and_then(|p| string(p, "Status")).as_deref() {
                Some("queued" | "active" | "suspended") => {
                    let so_far = props
                        .and_then(|p| p.get("Transferred").and_then(Variant::get::<u64>))
                        .unwrap_or(0);
                    if so_far != last {
                        last = so_far;
                        machine.tell(Arrival::Receiving(so_far));
                    }
                    return glib::ControlFlow::Continue;
                }
                Some("complete") => machine.end(Arrival::Done),
                Some(_) => machine.end(Arrival::Failed),
                // Removed once over: the file's length says how it ended.
                None => {
                    let whole = path.metadata().is_ok_and(|m| m.len() >= size);
                    machine.end(if whole {
                        Arrival::Done
                    } else {
                        Arrival::Failed
                    });
                }
            }
            glib::ControlFlow::Break
        });
    }

    /// The notification's buttons.
    fn hear_buttons(&self) {
        let Some(bus) = &self.0.session else {
            return;
        };
        let weak = Rc::downgrade(&self.0);
        let id = bus.subscribe_to_signal(
            Some(NOTIFY),
            Some(NOTIFY),
            Some("ActionInvoked"),
            Some(NOTIFY_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                let (Some(machine), Some((id, action))) = (
                    weak.upgrade().map(Machine),
                    signal.parameters.get::<(u32, String)>(),
                ) else {
                    return;
                };
                machine.pressed(id, &action);
            },
        );
        std::mem::forget(id);
    }

    fn pressed(&self, id: u32, action: &str) {
        let ours = self
            .0
            .incoming
            .borrow()
            .as_ref()
            .is_some_and(|i| i.notification == id);
        match action {
            "accept" if ours => self.accept(),
            "decline" if ours => self.end(Arrival::Failed),
            "cancel" if ours => {
                let transfer = self
                    .0
                    .incoming
                    .borrow()
                    .as_ref()
                    .map(|i| i.transfer.clone());
                if let (Some(bus), Some(transfer)) = (&self.0.session, transfer)
                    && let Err(error) = call_on(bus, OBEX, &transfer, TRANSFER, "Cancel", None)
                {
                    tracing::warn!(%error, "cannot cancel");
                }
                self.end(Arrival::Failed);
            }
            "show" => self.show(id),
            _ => {}
        }
    }

    /// Selects the received file in Files.
    fn show(&self, id: u32) {
        let path = RECEIVED.with(|r| {
            r.borrow()
                .as_ref()
                .filter(|(of, _)| *of == id)
                .map(|(_, path)| path.clone())
        });
        let (Some(bus), Some(path)) = (&self.0.session, path) else {
            return;
        };
        let uri = gio::File::for_path(path).uri().to_string();
        later(
            bus,
            (
                "org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1",
                "ShowItems",
            ),
            Some(&(vec![uri], "").to_variant()),
            TIMEOUT_MS,
            |result| {
                if let Err(error) = result {
                    tracing::warn!(%error, "cannot show the file");
                }
            },
        );
    }
}

thread_local! {
    /// The last file received, and the notification that offers to show it.
    static RECEIVED: RefCell<Option<(u32, PathBuf)>> = const { RefCell::new(None) };
}

#[cfg(test)]
mod tests {
    use alder_system::bluetooth::CardProfile;

    use super::*;

    fn card(active: &str) -> Card {
        let profile = |name: &str, description: &str, available| CardProfile {
            name: name.to_owned(),
            description: description.to_owned(),
            available,
        };
        Card {
            name: "bluez_card.00".to_owned(),
            address: "00".to_owned(),
            active: active.to_owned(),
            profiles: vec![
                profile("a2dp-sink", "Playback (A2DP Sink, codec LDAC)", true),
                profile(
                    "a2dp-sink-sbc_xq",
                    "Playback (A2DP Sink, codec SBC-XQ)",
                    true,
                ),
                profile("a2dp-sink-aac", "Playback (A2DP Sink, codec AAC)", false),
                profile("headset-head-unit", "Headset Head Unit", true),
            ],
            codec: Some("ldac".to_owned()),
        }
    }

    #[test]
    fn a_card_reads_as_what_it_can_do_and_is_put_on_a_profile_it_has() {
        let heard = audio(&card("a2dp-sink"));
        assert!(
            heard
                .as_ref()
                .is_some_and(|a| a.takes_calls && a.chosen.is_none())
        );
        assert_eq!(
            heard.map(|a| a.supported),
            Some(vec![Codec::Ldac, Codec::Sbc])
        );
        let chosen = audio(&card("a2dp-sink-sbc_xq")).and_then(|a| a.chosen);
        assert_eq!(chosen, Some(Codec::Sbc));
        let card = card("a2dp-sink");
        assert_eq!(
            profile_for(&card, Use::Music, Some(Codec::Sbc)),
            Some("a2dp-sink-sbc_xq")
        );
        assert_eq!(
            profile_for(&card, Use::Music, Some(Codec::Ldac)),
            Some("a2dp-sink")
        );
        assert_eq!(profile_for(&card, Use::Music, Some(Codec::Aac)), None);
        assert_eq!(
            profile_for(&card, Use::Calls, None),
            Some("headset-head-unit")
        );
    }

    #[test]
    fn a_senders_name_stays_in_the_folder() {
        let folder = Path::new("/nonexistent-folder");
        assert_eq!(free_name(folder, "../../.bashrc"), folder.join(".bashrc"));
        assert_eq!(free_name(folder, ".."), folder.join("file"));
        assert_eq!(grouped(482_913), "482 913");
    }
}
