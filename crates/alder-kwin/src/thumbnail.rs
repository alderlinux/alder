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
    /// `Format_RGBX8888` (16): bytes R, G, B, x. What a whole-desk capture sends.
    Rgbx8888,
    /// `Format_RGBA8888` (17): bytes R, G, B, A, straight alpha.
    Rgba8888,
    /// `Format_RGBA8888_Premultiplied` (18): bytes R, G, B, A.
    Rgba8888Premultiplied,
}

impl Format {
    pub fn from_qimage(n: u32) -> Option<Format> {
        match n {
            4 => Some(Format::Rgb32),
            5 => Some(Format::Argb32),
            6 => Some(Format::Argb32Premultiplied),
            16 => Some(Format::Rgbx8888),
            17 => Some(Format::Rgba8888),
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
    let call = Call::Window(uuid);
    match request(conn, call, false, MAX_BYTES).await {
        Ok(picture) => Some(picture),
        Err(e) => {
            tracing::warn!("thumbnail {uuid}: {e}");
            None
        }
    }
}

/// What a screenshot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    /// Every screen.
    Workspace,
    /// The window that has focus, with its decoration.
    ActiveWindow,
}

/// Why KWin gave no picture.
#[derive(Debug)]
pub enum CaptureError {
    /// There is no such window (nothing has focus).
    NoWindow,
    Failed(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::NoWindow => f.write_str("no window to capture"),
            CaptureError::Failed(e) => f.write_str(e),
        }
    }
}
impl std::error::Error for CaptureError {}

/// A whole-desk picture bigger than this is not read: four 8K screens are about 530 MB.
const MAX_SHOT_BYTES: usize = 768 * 1024 * 1024;

/// Take a screenshot at the screens' own resolution, without the pointer. The caller must be one
/// KWin lets use `ScreenShot2`: its desktop file lists the interface.
pub async fn capture(conn: &gio::DBusConnection, shot: Shot) -> Result<Thumbnail, CaptureError> {
    let call = match shot {
        Shot::Workspace => Call::Workspace,
        Shot::ActiveWindow => Call::ActiveWindow,
    };
    request(conn, call, true, MAX_SHOT_BYTES).await
}

#[derive(Clone, Copy)]
enum Call<'a> {
    Window(&'a str),
    Workspace,
    ActiveWindow,
}

async fn request(
    conn: &gio::DBusConnection,
    call: Call<'_>,
    decoration: bool,
    max: usize,
) -> Result<Thumbnail, CaptureError> {
    let failed = |what: &str| CaptureError::Failed(what.to_owned());
    let (read_end, write_end) = pipe().ok_or_else(|| failed("no pipe"))?;
    let fds = gio::UnixFDList::new();
    let idx = fds
        .append(write_end)
        .map_err(|e| CaptureError::Failed(e.to_string()))?;
    let mut options = std::collections::HashMap::<String, glib::Variant>::from([
        ("native-resolution".to_owned(), true.to_variant()),
        ("include-cursor".to_owned(), false.to_variant()),
    ]);
    if decoration {
        options.insert("include-decoration".to_owned(), true.to_variant());
    }
    let handle = glib::variant::Handle(idx);
    let (method, params) = match call {
        Call::Window(uuid) => ("CaptureWindow", (uuid, options, handle).to_variant()),
        Call::Workspace => ("CaptureWorkspace", (options, handle).to_variant()),
        Call::ActiveWindow => ("CaptureActiveWindow", (options, handle).to_variant()),
    };
    let reply = conn
        .call_with_unix_fd_list_future(
            Some(NAME),
            PATH,
            IFACE,
            method,
            Some(&params),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            Some(&fds),
        )
        .await;
    // KWin has its own duplicate of the write end; ours must go, or the read never ends.
    drop(fds);
    let (reply, _) = reply.map_err(|e| {
        let name = gio::DBusError::remote_error(&e).unwrap_or_default();
        if name.ends_with(".NoActiveWindow") || name.ends_with(".InvalidWindow") {
            CaptureError::NoWindow
        } else {
            CaptureError::Failed(e.to_string())
        }
    })?;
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
    let number = |key: &str| {
        get(key)
            .and_then(|v| v.get::<u32>())
            .ok_or_else(|| failed("the reply has no image description"))
    };
    let width = i32::try_from(number("width")?)
        .ok()
        .ok_or_else(|| failed("width"))?;
    let height = i32::try_from(number("height")?)
        .ok()
        .ok_or_else(|| failed("height"))?;
    let stride = usize::try_from(number("stride")?)
        .ok()
        .ok_or_else(|| failed("stride"))?;
    let layout = number("format")?;
    let format = Format::from_qimage(layout)
        .ok_or_else(|| CaptureError::Failed(format!("unknown pixel layout {layout}")))?;
    let want = usize::try_from(height)
        .ok()
        .and_then(|h| stride.checked_mul(h))
        .filter(|&w| w > 0 && w <= max)
        .ok_or_else(|| failed("the picture's size is out of range"))?;
    let bytes = read_all(read_end, want, max)
        .await
        .filter(|b| b.len() >= want)
        .ok_or_else(|| failed("the picture's pixels did not arrive"))?;
    Ok(Thumbnail {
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

async fn read_all(fd: OwnedFd, want: usize, max: usize) -> Option<Vec<u8>> {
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
        if out.len() > max {
            return None;
        }
    }
}
