//! The KWin adapter passes the same suite as the fake, against a stub of KWin's input-device
//! objects on a peer-to-peer D-Bus connection (no bus daemon needed).

use std::sync::{Arc, Mutex};

use alder_appearance::kwin_input::{KwinDevices, MANAGER_PATH};
use alder_appearance_core::devices::{Device, conformance, sample_mouse, sample_touchpad};
use gio::prelude::*;
use glib::Variant;

type Shared = Arc<Mutex<Vec<Device>>>;

const XML: &str = r#"<node>
  <interface name="org.kde.KWin.InputDevice">
    <property name="pointer" type="b" access="read"/>
    <property name="touchpad" type="b" access="read"/>
    <property name="supportsLeftHanded" type="b" access="read"/>
    <property name="supportsPointerAcceleration" type="b" access="read"/>
    <property name="supportsPointerAccelerationProfileFlat" type="b" access="read"/>
    <property name="supportsNaturalScroll" type="b" access="read"/>
    <property name="supportsDisableWhileTyping" type="b" access="read"/>
    <property name="tapFingerCount" type="i" access="read"/>
    <property name="leftHanded" type="b" access="readwrite"/>
    <property name="pointerAcceleration" type="d" access="readwrite"/>
    <property name="pointerAccelerationProfileFlat" type="b" access="readwrite"/>
    <property name="pointerAccelerationProfileAdaptive" type="b" access="readwrite"/>
    <property name="tapToClick" type="b" access="readwrite"/>
    <property name="naturalScroll" type="b" access="readwrite"/>
    <property name="disableWhileTyping" type="b" access="readwrite"/>
    <property name="leftHandedEnabledByDefault" type="b" access="read"/>
    <property name="defaultPointerAcceleration" type="d" access="read"/>
    <property name="defaultPointerAccelerationProfileFlat" type="b" access="read"/>
    <property name="tapToClickEnabledByDefault" type="b" access="read"/>
    <property name="naturalScrollEnabledByDefault" type="b" access="read"/>
    <property name="disableWhileTypingEnabledByDefault" type="b" access="read"/>
  </interface>
  <interface name="org.kde.KWin.InputDeviceManager">
    <property name="devicesSysNames" type="as" access="read"/>
  </interface>
</node>"#;

fn lock(devices: &Shared) -> std::sync::MutexGuard<'_, Vec<Device>> {
    devices.lock().unwrap_or_else(|e| e.into_inner())
}

fn get(devices: &Shared, id: &str, name: &str) -> Variant {
    let all = lock(devices);
    let Some(d) = all.iter().find(|d| d.id == id) else {
        return false.to_variant();
    };
    match name {
        "pointer" => d.pointer.to_variant(),
        "touchpad" => d.touchpad.to_variant(),
        "supportsLeftHanded" => d.supports_left_handed.to_variant(),
        "supportsPointerAcceleration" => d.supports_acceleration.to_variant(),
        "supportsPointerAccelerationProfileFlat" => d.supports_flat.to_variant(),
        "supportsNaturalScroll" => d.supports_natural_scroll.to_variant(),
        "supportsDisableWhileTyping" => d.supports_disable_while_typing.to_variant(),
        "tapFingerCount" => d.tap_fingers.to_variant(),
        "leftHanded" => d.left_handed.to_variant(),
        "pointerAcceleration" => d.acceleration.to_variant(),
        "pointerAccelerationProfileFlat" => d.flat.to_variant(),
        "pointerAccelerationProfileAdaptive" => (!d.flat).to_variant(),
        "tapToClick" => d.tap_to_click.to_variant(),
        "naturalScroll" => d.natural_scroll.to_variant(),
        "disableWhileTyping" => d.disable_while_typing.to_variant(),
        "leftHandedEnabledByDefault" => d.defaults.left_handed.to_variant(),
        "defaultPointerAcceleration" => d.defaults.acceleration.to_variant(),
        "defaultPointerAccelerationProfileFlat" => d.defaults.flat.to_variant(),
        "tapToClickEnabledByDefault" => d.defaults.tap_to_click.to_variant(),
        "naturalScrollEnabledByDefault" => d.defaults.natural_scroll.to_variant(),
        "disableWhileTypingEnabledByDefault" => d.defaults.disable_while_typing.to_variant(),
        _ => false.to_variant(),
    }
}

/// KWin's behaviour: a property the device does not support is accepted and ignored; a range is
/// clamped.
fn set(devices: &Shared, id: &str, name: &str, v: &Variant) {
    let mut all = lock(devices);
    let Some(d) = all.iter_mut().find(|d| d.id == id) else {
        return;
    };
    let b = v.get::<bool>().unwrap_or(false);
    match name {
        "leftHanded" if d.supports_left_handed => d.left_handed = b,
        "pointerAcceleration" if d.supports_acceleration => {
            d.acceleration = v.get::<f64>().unwrap_or(0.0).clamp(-1.0, 1.0);
        }
        "pointerAccelerationProfileFlat" if d.supports_flat => d.flat = b,
        "pointerAccelerationProfileAdaptive" if d.supports_flat => d.flat = !b,
        "tapToClick" if d.tap_fingers > 0 => d.tap_to_click = b,
        "naturalScroll" if d.supports_natural_scroll => d.natural_scroll = b,
        "disableWhileTyping" if d.supports_disable_while_typing => d.disable_while_typing = b,
        _ => {}
    }
}

fn export(conn: &gio::DBusConnection, devices: &Shared) {
    let node = gio::DBusNodeInfo::for_xml(XML).expect("xml");
    let dev_iface = node
        .lookup_interface("org.kde.KWin.InputDevice")
        .expect("iface");
    let mgr_iface = node
        .lookup_interface("org.kde.KWin.InputDeviceManager")
        .expect("iface");
    let d = devices.clone();
    let reg = conn
        .register_object(MANAGER_PATH, &mgr_iface)
        .property(move |_, _, _, _, _| {
            let names: Vec<String> = lock(&d).iter().map(|d| d.id.clone()).collect();
            names.to_variant()
        })
        .build()
        .expect("register manager");
    let _ = reg;
    // An object for each device name the suite uses; the manager lists the ones present.
    for id in ["m", "t", "m2"] {
        let (dg, ds) = (devices.clone(), devices.clone());
        let (name, name2) = (id.to_owned(), id.to_owned());
        let reg = conn
            .register_object(&format!("{MANAGER_PATH}/{id}"), &dev_iface)
            .property(move |_, _, _, _, prop| get(&dg, &name, prop))
            .set_property(move |_, _, _, _, prop, value| {
                set(&ds, &name2, prop, &value);
                true
            })
            .build()
            .expect("register device");
        let _ = reg;
    }
}

type Plug = Box<dyn Fn(&str)>;

fn stub() -> (KwinDevices, Plug) {
    let devices: Shared = Arc::new(Mutex::new(vec![sample_mouse("m"), sample_touchpad("t")]));
    let dir = tempfile::tempdir().expect("tempdir");
    let address = format!("unix:path={}", dir.path().join("bus").display());
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let d = devices.clone();
    let guid = gio::dbus_generate_guid();
    let server_addr = address.clone();
    std::thread::spawn(move || {
        let context = glib::MainContext::new();
        let main_loop = glib::MainLoop::new(Some(&context), false);
        let outcome = context.with_thread_default(|| {
            let server = gio::DBusServer::new_sync(
                &server_addr,
                gio::DBusServerFlags::AUTHENTICATION_ALLOW_ANONYMOUS,
                &guid,
                None,
                gio::Cancellable::NONE,
            )
            .expect("server");
            server.connect_new_connection(move |_, conn| {
                export(conn, &d);
                // Held for the life of the thread.
                std::mem::forget(conn.clone());
                true
            });
            server.start();
            let _ = tx.send(());
            main_loop.run();
            drop(server);
        });
        if let Err(e) = outcome {
            eprintln!("stub: {e}");
        }
    });
    rx.recv().expect("stub started");
    let conn = gio::DBusConnection::for_address_sync(
        &address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT,
        None,
        gio::Cancellable::NONE,
    )
    .expect("client");
    std::mem::forget(dir);
    let plugger = devices.clone();
    (
        KwinDevices::new(conn, None),
        Box::new(move |id: &str| lock(&plugger).push(sample_mouse(id))),
    )
}

#[test]
fn the_kwin_adapter_passes_the_shared_suite() {
    assert_eq!(conformance(stub), Ok(()));
}
