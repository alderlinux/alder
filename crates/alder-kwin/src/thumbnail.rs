//! Window pictures for the taskbar's hover cards, from `org.kde.KWin.ScreenShot2.CaptureWindow`.
//!
//! This is a still, not a live stream: KWin's `zkde_screencast_unstable_v1` would give a PipeWire
//! stream, which needs libpipewire in the shell, a screencast session for each visible window, and
//! KWin's GPU path (see docs/kwin-findings.md). A still taken when a card opens, and again while it
//! stays open, is what the shell can honestly do today.
//!
//! The call returns the image's description and writes the pixels to a pipe we pass in. The
//! pixels are a `QImage`'s bytes, so [`Format`] names the `QImage::Format` values we understand.

use std::os::fd::OwnedFd;

use gio::prelude::*;
use glib::variant::ToVariant;

const NAME: &str = "org.kde.KWin";
const PATH: &str = "/org/kde/KWin/ScreenShot2";
const IFACE: &str = "org.kde.KWin.ScreenShot2";
const TIMEOUT_MS: i32 = 4000;
/// A window picture bigger than this is not read (a 8K window is ~130 MB): the card shows the icon.
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// The pixel layouts of `QImage::Format` that KWin sends and we can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// `Format_RGB32` (4): 0xffRRGGBB, little endian: bytes B, G, R, x.
    Rgb32,
    /// `Format_ARGB32` (5): bytes B, G, R, A, straight alpha.
    Argb32,
    /// `Format_ARGB32_Premultiplied` (6): bytes B, G, R, A.
    Argb32Premultiplied,
    /// `Format_RGBA8888_Premultiplied` (18): bytes R, G, B, A.
    Rgba8888Premultiplied,
}

impl Format {
    pub fn from_qimage(n: u32) -> Option<Format> {
        match n {
            4 => Some(Format::Rgb32),
            5 => Some(Format::Argb32),
            6 => Some(Format::Argb32Premultiplied),
            18 => Some(Format::Rgba8888Premultiplied),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Thumbnail {
    pub width: i32,
    pub height: i32,
    pub stride: usize,
    pub format: Format,
    pub bytes: Vec<u8>,
}

/// Capture one window. `uuid` is the window's uuid with braces. `None` when KWin refuses (the
/// window is minimised, on another desktop and not renderable, or the call is not permitted) or the
/// layout is one we do not read; the caller shows the app's icon instead.
pub async fn capture_window(conn: &gio::DBusConnection, uuid: &str) -> Option<Thumbnail> {
    let (read_end, write_end) = pipe()?;
    let fds = gio::UnixFDList::new();
    let idx = fds.append(write_end).ok()?;
    let options = std::collections::HashMap::<String, glib::Variant>::from([
        ("native-resolution".to_owned(), true.to_variant()),
        ("include-cursor".to_owned(), false.to_variant()),
    ]);
    let params = (uuid, options, glib::variant::Handle(idx)).to_variant();
    let reply = conn
        .call_with_unix_fd_list_future(
            Some(NAME),
            PATH,
            IFACE,
            "CaptureWindow",
            Some(&params),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            Some(&fds),
        )
        .await;
    // KWin has its own duplicate of the write end; ours must go, or the read never ends.
    drop(fds);
    let (reply, _) = match reply {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("thumbnail {uuid}: {e}");
            return None;
        }
    };
    let meta = reply.child_value(0);
    let get = |key: &str| {
        (0..meta.n_children()).find_map(|i| {
            let e = meta.child_value(i);
            (e.child_value(0).str() == Some(key)).then(|| {
                let v = e.child_value(1);
                v.as_variant().unwrap_or(v)
            })
        })
    };
    let width = get("width")?
        .get::<u32>()
        .and_then(|v| i32::try_from(v).ok())?;
    let height = get("height")?
        .get::<u32>()
        .and_then(|v| i32::try_from(v).ok())?;
    let stride = usize::try_from(get("stride")?.get::<u32>()?).ok()?;
    let format = Format::from_qimage(get("format")?.get::<u32>()?)?;
    let want = stride.checked_mul(usize::try_from(height).ok()?)?;
    if want == 0 || want > MAX_BYTES {
        return None;
    }
    let bytes = read_all(read_end, want).await?;
    (bytes.len() >= want).then_some(Thumbnail {
        width,
        height,
        stride,
        format,
        bytes,
    })
}

fn pipe() -> Option<(OwnedFd, OwnedFd)> {
    let (r, w) = std::io::pipe().ok()?;
    Some((OwnedFd::from(r), OwnedFd::from(w)))
}

async fn read_all(fd: OwnedFd, want: usize) -> Option<Vec<u8>> {
    let stream = gio_unix::InputStream::take_fd(fd);
    let mut out: Vec<u8> = Vec::with_capacity(want);
    loop {
        let (buf, n) = stream
            .read_future(vec![0u8; 1 << 20], glib::Priority::DEFAULT)
            .await
            .ok()?;
        if n == 0 {
            return Some(out);
        }
        out.extend_from_slice(buf.get(..n)?);
        if out.len() > MAX_BYTES {
            return None;
        }
    }
}
