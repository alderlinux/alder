//! LocalSearch over the session bus. It is only ever asked: every call carries
//! `NO_AUTO_START`, so a missing indexer is [`IndexError::Unavailable`] and is never started.

use std::io::Read;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use alder_fileops::Path;
use gio::prelude::*;
use gio::{DBusCallFlags, DBusConnection};
use glib::Variant;

use super::index::{Ask, Index, IndexError, IndexedFolder};
use super::sparql;

const NAME: &str = "org.freedesktop.LocalSearch3";
const ENDPOINT: &str = "/org/freedesktop/Tracker3/Endpoint";
const ENDPOINT_INTERFACE: &str = "org.freedesktop.Tracker3.Endpoint";
const MINER: &str = "/org/freedesktop/Tracker3/Miner/Files";
const MINER_INTERFACE: &str = "org.freedesktop.Tracker3.Miner";
const SETTINGS: &str = "org.freedesktop.Tracker3.Miner.Files";
const TIMEOUT_MS: i32 = 3000;
const READ_WAIT: Duration = Duration::from_secs(5);
/// The most bytes read of one answer.
const ANSWER_BOUND: u64 = 8 * 1024 * 1024;
/// JSON-LD format of `Serialize`.
const JSON_LD: i32 = 2;

/// The index, asked over the session bus.
#[derive(Debug, Default)]
pub struct BusIndex;

fn connection() -> Result<DBusConnection, IndexError> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .map_err(|_e| IndexError::Unavailable)
}

fn special_dir(name: &str) -> Option<String> {
    let dir = match name {
        "DESKTOP" => glib::UserDirectory::Desktop,
        "DOCUMENTS" => glib::UserDirectory::Documents,
        "DOWNLOAD" => glib::UserDirectory::Downloads,
        "MUSIC" => glib::UserDirectory::Music,
        "PICTURES" => glib::UserDirectory::Pictures,
        "PUBLIC_SHARE" => glib::UserDirectory::PublicShare,
        "TEMPLATES" => glib::UserDirectory::Templates,
        "VIDEOS" => glib::UserDirectory::Videos,
        _ => return None,
    };
    glib::user_special_dir(dir).map(|p| p.to_string_lossy().into_owned())
}

/// What the indexer says it is doing; an error if it is not running.
fn status(connection: &DBusConnection) -> Result<String, IndexError> {
    let reply = connection
        .call_sync(
            Some(NAME),
            MINER,
            MINER_INTERFACE,
            "GetStatus",
            None,
            None,
            DBusCallFlags::NO_AUTO_START,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .map_err(|_e| IndexError::Unavailable)?;
    reply
        .child_value(0)
        .get::<String>()
        .ok_or_else(|| IndexError::Unreadable("GetStatus".to_owned()))
}

impl Index for BusIndex {
    fn folders(&self) -> Result<Vec<IndexedFolder>, IndexError> {
        let connection = connection()?;
        let settled = status(&connection)? == "Idle";
        let source = gio::SettingsSchemaSource::default().ok_or(IndexError::Unavailable)?;
        if source.lookup(SETTINGS, true).is_none() {
            return Err(IndexError::Unavailable);
        }
        let settings = gio::Settings::new(SETTINGS);
        let home = glib::home_dir().to_string_lossy().into_owned();
        // Only the recursive list: a folder indexed without its subfolders is walked instead.
        let folders = settings
            .strv("index-recursive-directories")
            .iter()
            .filter_map(|e| sparql::expand_folder(e.as_str(), &home, &special_dir))
            .map(|path| IndexedFolder { path, settled })
            .collect();
        Ok(folders)
    }

    fn candidates(&self, ask: &Ask) -> Result<Vec<Path>, IndexError> {
        let connection = connection()?;
        let (mut reader, writer) = std::io::pipe().map_err(|_e| IndexError::Unavailable)?;
        let (tx, rx) = mpsc::channel();
        struct JoinOnDrop(Option<thread::JoinHandle<()>>);
        impl Drop for JoinOnDrop {
            fn drop(&mut self) {
                if let Some(handle) = self.0.take() {
                    let _ = handle.join();
                }
            }
        }

        let reader_handle = thread::Builder::new()
            .name("alder-search-read".to_owned())
            .spawn(move || {
                let mut bytes = Vec::new();
                let read = reader.by_ref().take(ANSWER_BOUND).read_to_end(&mut bytes);
                // The receiver is gone only if the caller gave up; there is no one to tell.
                drop(tx.send(read.map(|_n| bytes)));
            })
            .map_err(|_| IndexError::Unavailable)?;
        let _join_reader = JoinOnDrop(Some(reader_handle));
        let fds = gio::UnixFDList::from_array([std::os::fd::OwnedFd::from(writer)]);
        let params = Variant::tuple_from_iter([
            sparql::query(ask).to_variant(),
            glib::variant::Handle(0).to_variant(),
            0i32.to_variant(),
            JSON_LD.to_variant(),
            glib::VariantDict::new(None).end(),
        ]);
        let called = connection.call_with_unix_fd_list_sync(
            Some(NAME),
            ENDPOINT,
            ENDPOINT_INTERFACE,
            "Serialize",
            Some(&params),
            None,
            DBusCallFlags::NO_AUTO_START,
            TIMEOUT_MS,
            Some(&fds),
            gio::Cancellable::NONE,
        );
        // Our copy of the write end closes here, so the reader sees the end of the answer once
        // the indexer has closed its own.
        drop(fds);
        called.map_err(|_e| IndexError::Unavailable)?;
        let bytes = rx
            .recv_timeout(READ_WAIT)
            .map_err(|_e| IndexError::Unavailable)?
            .map_err(|e| IndexError::Unreadable(e.to_string()))?;
        sparql::parse_answer(&String::from_utf8_lossy(&bytes))
    }
}
