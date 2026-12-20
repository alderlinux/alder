//! `org.freedesktop.FileManager1` on the session bus: other people's apps ("Show in folder" in a
//! browser, a chat client, a screenshot tool) reach Files through the same door as Alder's own.
//!
//! Every call becomes an [`alder_apps::door::FilesDoor`], which is what the command line
//! produces too, so there is one way in. Files does not become the default file manager here
//! (#410): the name is requested without queueing, so a file manager that already owns it keeps
//! it and Files carries on under `dev.alderlinux.Files` alone.
//!
//! `ShowItemProperties` is declared, because callers probe for it, and answers `NotSupported`
//! until the Properties page exists (#786).
use alder_apps::door::FilesDoor;
use libadwaita::{
    gio::{self, BusNameOwnerFlags, BusType, DBusConnection, DBusError},
    glib,
};
use std::path::PathBuf;

/// The well-known name and object path the specification fixes.
pub const NAME: &str = "org.freedesktop.FileManager1";
pub const PATH: &str = "/org/freedesktop/FileManager1";

const XML: &str = r#"<node>
  <interface name="org.freedesktop.FileManager1">
    <method name="ShowFolders">
      <arg type="as" name="URIs" direction="in"/>
      <arg type="s" name="StartupId" direction="in"/>
    </method>
    <method name="ShowItems">
      <arg type="as" name="URIs" direction="in"/>
      <arg type="s" name="StartupId" direction="in"/>
    </method>
    <method name="ShowItemProperties">
      <arg type="as" name="URIs" direction="in"/>
      <arg type="s" name="StartupId" direction="in"/>
    </method>
  </interface>
</node>"#;

/// Why a call is answered with an error instead of opening anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Every location given was unusable (not a local `file:` URI).
    InvalidArgs,
    /// The method exists on the interface but Files cannot do it yet.
    NotSupported,
}

impl Refusal {
    fn error_name(self) -> &'static str {
        match self {
            Self::InvalidArgs => "org.freedesktop.DBus.Error.InvalidArgs",
            Self::NotSupported => "org.freedesktop.DBus.Error.NotSupported",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::InvalidArgs => "expected local file: URIs",
            Self::NotSupported => "Files cannot show properties yet",
        }
    }
}

/// A local, absolute path from a `file:` URI; anything else (another scheme, a remote host, a
/// relative reference) is refused rather than guessed at.
fn local(uri: &str) -> Option<PathBuf> {
    let (path, host) = glib::filename_from_uri(uri).ok()?;
    host.is_none_or(|h| h.is_empty()).then_some(path)
}

/// What a method call asks Files to do, in door form. Unusable URIs are dropped and counted by
/// the model; if there were URIs and none was usable the caller is told.
pub fn doors(method: &str, uris: &[String]) -> Result<Vec<FilesDoor>, Refusal> {
    let paths: Vec<PathBuf> = uris.iter().filter_map(|u| local(u)).collect();
    if paths.is_empty() && !uris.is_empty() {
        return Err(Refusal::InvalidArgs);
    }
    match method {
        "ShowFolders" => Ok(paths.into_iter().map(FilesDoor::Open).collect()),
        "ShowItems" => Ok(vec![FilesDoor::Show(paths)]),
        _ => Err(Refusal::NotSupported),
    }
}

/// Serve the interface on `connection`, handing each door to `open` on the connection's thread.
///
/// # Errors
/// The connection refused the object.
pub fn register(
    connection: &DBusConnection,
    open: impl Fn(FilesDoor) + 'static,
) -> Result<gio::RegistrationId, glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = node
        .lookup_interface("org.freedesktop.FileManager1")
        .ok_or_else(|| glib::Error::new(DBusError::InvalidArgs, "no interface"))?;
    connection
        .register_object(PATH, &interface)
        .method_call(move |_, _, _, _, method, parameters, invocation| {
            let Some((uris, _startup)) = parameters.get::<(Vec<String>, String)>() else {
                invocation.return_dbus_error(
                    Refusal::InvalidArgs.error_name(),
                    Refusal::InvalidArgs.message(),
                );
                return;
            };
            match doors(method, &uris) {
                Ok(list) => {
                    list.into_iter().for_each(&open);
                    invocation.return_value(None);
                }
                Err(refusal) => {
                    invocation.return_dbus_error(refusal.error_name(), refusal.message());
                }
            }
        })
        .build()
}

/// Own the name on the session bus and serve the object, without queueing for a name another
/// file manager holds.
pub fn own(open: impl Fn(FilesDoor) + Clone + 'static) -> gio::OwnerId {
    gio::bus_own_name(
        BusType::Session,
        NAME,
        BusNameOwnerFlags::DO_NOT_QUEUE,
        move |connection, _| {
            if let Err(error) = register(&connection, open.clone()) {
                tracing::error!(%error, "cannot serve {NAME}");
            }
        },
        |_, _| tracing::info!("serving {NAME}"),
        |_, _| tracing::info!("{NAME} is owned by another program; Files does not take it"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use glib::prelude::ToVariant;

    fn uris(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn local_uris_become_doors_and_everything_else_is_refused() {
        let got = doors(
            "ShowItems",
            &uris(&["file:///home/a%20b/x.txt", "file:///home/c"]),
        );
        assert_eq!(
            got,
            Ok(vec![FilesDoor::Show(vec![
                "/home/a b/x.txt".into(),
                "/home/c".into()
            ])])
        );
        assert_eq!(
            doors("ShowFolders", &uris(&["file:///a", "file:///b"])),
            Ok(vec![
                FilesDoor::Open("/a".into()),
                FilesDoor::Open("/b".into())
            ])
        );
        // A usable URI keeps the call alive; the unusable one is dropped.
        assert_eq!(
            doors("ShowItems", &uris(&["sftp://host/x", "file:///y"])),
            Ok(vec![FilesDoor::Show(vec!["/y".into()])])
        );
        for bad in [
            "sftp://host/x",
            "file://host/x",
            "/plain/path",
            "x",
            "",
            "http://a/b",
        ] {
            assert_eq!(
                doors("ShowItems", &uris(&[bad])),
                Err(Refusal::InvalidArgs),
                "{bad}"
            );
        }
        assert_eq!(doors("ShowItems", &[]), Ok(vec![FilesDoor::Show(vec![])]));
        assert_eq!(doors("ShowFolders", &[]), Ok(vec![]));
        assert_eq!(
            doors("ShowItemProperties", &uris(&["file:///a"])),
            Err(Refusal::NotSupported)
        );
    }

    /// A private session bus in a temporary folder: no activation, no other owners.
    struct Bus {
        daemon: std::process::Child,
        address: String,
        _dir: tempfile::TempDir,
    }

    impl Bus {
        fn start() -> Result<Self, Box<dyn std::error::Error>> {
            let dir = tempfile::tempdir()?;
            let socket = dir.path().join("bus");
            let address = format!("unix:path={}", socket.display());
            let config = dir.path().join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth>\
                     <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
                     <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>"
                ),
            )?;
            let daemon = std::process::Command::new("dbus-daemon")
                .arg("--nofork")
                .arg(format!("--config-file={}", config.display()))
                .spawn()?;
            let mut bus = Self {
                daemon,
                address,
                _dir: dir,
            };
            for _ in 0..500 {
                if socket.exists() {
                    return Ok(bus);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            bus.daemon.kill()?;
            Err("dbus-daemon did not come up".into())
        }

        fn connect(&self) -> Result<DBusConnection, glib::Error> {
            DBusConnection::for_address_sync(
                &self.address,
                gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                    | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
                None,
                gio::Cancellable::NONE,
            )
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    async fn call(client: &DBusConnection, method: &str, uris: &[&str]) -> Result<(), glib::Error> {
        let uris: Vec<String> = uris.iter().map(|s| (*s).to_owned()).collect();
        client
            .call_future(
                Some(NAME),
                PATH,
                NAME,
                method,
                Some(&(uris, "").to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                5000,
            )
            .await
            .map(|_| ())
    }

    /// Needs `dbus-daemon` (the build environment has it). Nothing here touches the user's bus.
    #[test]
    fn the_interface_is_served_on_a_private_bus_and_a_second_owner_is_left_alone()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::{cell::RefCell, rc::Rc, time::Duration};
        let bus = Bus::start()?;
        let context = glib::MainContext::new();
        context.with_thread_default(|| -> Result<(), Box<dyn std::error::Error>> {
            let server = bus.connect()?;
            let client = bus.connect()?;
            let seen: Rc<RefCell<Vec<FilesDoor>>> = Rc::default();
            let log = seen.clone();
            let _registration = register(&server, move |door| log.borrow_mut().push(door))?;
            let owned = Rc::new(RefCell::new(None));
            let flag = owned.clone();
            let lost = Rc::new(RefCell::new(false));
            let lost_flag = lost.clone();
            let _owner = gio::bus_own_name_on_connection(
                &server,
                NAME,
                BusNameOwnerFlags::DO_NOT_QUEUE,
                move |_, _| *flag.borrow_mut() = Some(true),
                move |_, _| *lost_flag.borrow_mut() = true,
            );
            context.block_on(async {
                glib::future_with_timeout(Duration::from_secs(5), async {
                    while owned.borrow().is_none() {
                        glib::timeout_future(Duration::from_millis(5)).await;
                    }
                })
                .await
            })?;
            let result: Result<(), Box<dyn std::error::Error>> = context.block_on(async {
                call(
                    &client,
                    "ShowItems",
                    &["file:///d/a%20b.txt", "file:///d/c.txt", "file:///e/f"],
                )
                .await?;
                call(&client, "ShowFolders", &["file:///x", "file:///y"]).await?;
                // Nothing usable, and the one method Files cannot do yet, are errors the
                // caller can read; neither opens anything.
                let bad = call(&client, "ShowItems", &["sftp://host/x"]).await;
                assert!(bad.is_err_and(|e| e.to_string().contains("InvalidArgs")));
                let props = call(&client, "ShowItemProperties", &["file:///x"]).await;
                assert!(props.is_err_and(|e| e.to_string().contains("NotSupported")));
                // The wrong signature never reaches the handler.
                let wrong = client
                    .call_future(
                        Some(NAME),
                        PATH,
                        NAME,
                        "ShowItems",
                        Some(&("x",).to_variant()),
                        None,
                        gio::DBusCallFlags::NONE,
                        5000,
                    )
                    .await;
                assert!(wrong.is_err());
                Ok(())
            });
            result?;
            assert_eq!(
                *seen.borrow(),
                [
                    FilesDoor::Show(vec!["/d/a b.txt".into(), "/d/c.txt".into(), "/e/f".into()]),
                    FilesDoor::Open("/x".into()),
                    FilesDoor::Open("/y".into()),
                ]
            );
            // Another program already owns the name: Files does not queue for it or take it.
            let second = bus.connect()?;
            let lost_second = Rc::new(RefCell::new(false));
            let l = lost_second.clone();
            let _second = gio::bus_own_name_on_connection(
                &second,
                NAME,
                BusNameOwnerFlags::DO_NOT_QUEUE,
                |_, _| (),
                move |_, _| *l.borrow_mut() = true,
            );
            context.block_on(async {
                glib::future_with_timeout(Duration::from_secs(5), async {
                    while !*lost_second.borrow() {
                        glib::timeout_future(Duration::from_millis(5)).await;
                    }
                })
                .await
            })?;
            assert!(!*lost.borrow(), "the first owner kept the name");
            Ok(())
        })?
    }
}
