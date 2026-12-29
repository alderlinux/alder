//! The PipeWire half: read the node's frames and send them on.

use std::cell::RefCell;
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::Duration;

use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use spa::param::format::{FormatProperties, MediaSubtype, MediaType};
use spa::param::video::{VideoFormat, VideoInfoRaw};
use spa::pod::Pod;

use super::frame::{Frame, PixelFormat, decimate};
use super::{MAX_WIDTH, Update, Updates};

/// At most this often a frame is sent on. The newest frame always goes, at the next beat: a window
/// that stops changing must end up showing its last picture, not the one before it.
const BEAT: Duration = Duration::from_millis(100);
const BYTES: usize = 4;

/// Tells the reader to stop.
pub struct Quit(pw::channel::Sender<()>);

impl Quit {
    pub fn send(&self) {
        if self.0.send(()).is_err() {
            tracing::debug!("the reader had already stopped");
        }
    }
}

/// Owns the PipeWire reader thread and stops + joins it on drop (`TAU-A020`).
pub struct Reader {
    quit: Quit,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.quit.send();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::warn!("the PipeWire reader panicked");
        }
    }
}

struct Data {
    info: VideoInfoRaw,
    updates: Updates,
    /// The newest frame, not yet sent.
    pending: Rc<RefCell<Option<Frame>>>,
}

/// Reads the PipeWire node `node` on a thread of its own.
pub fn start(node: u32, updates: Updates) -> Option<Reader> {
    let (tx, rx) = pw::channel::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("alder-screencast-pw".to_owned())
        .spawn(move || {
            if let Err(e) = read(node, &updates, rx) {
                tracing::warn!("screencast node {node}: {e}");
                super::say(&updates, Update::Failed(e.to_string()));
            }
        })
        .ok()?;
    Some(Reader {
        quit: Quit(tx),
        thread: Some(thread),
    })
}

fn read(node: u32, updates: &Updates, quit: pw::channel::Receiver<()>) -> Result<(), pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context.connect_rc(None)?;
    // The daemon going away (or any error on the connection) ends the stream: the owner falls back.
    let _core_listener = core
        .add_listener_local()
        .error({
            let (ml, updates) = (mainloop.clone(), updates.clone());
            move |_, _, res, msg| {
                super::say(
                    &updates,
                    Update::Failed(format!("PipeWire error {res}: {msg}")),
                );
                ml.quit();
            }
        })
        .register();
    let _quit = quit.attach(mainloop.loop_(), {
        let ml = mainloop.clone();
        move |()| ml.quit()
    });
    let stream = pw::stream::StreamBox::new(
        &core,
        "alder-taskbar-preview",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )?;
    let pending: Rc<RefCell<Option<Frame>>> = Rc::new(RefCell::new(None));
    let beat = mainloop.loop_().add_timer({
        let (pending, updates) = (pending.clone(), updates.clone());
        move |_| {
            let frame = pending.borrow_mut().take();
            if let Some(f) = frame {
                super::say(&updates, Update::Frame(f));
            }
        }
    });
    beat.update_timer(Some(BEAT), Some(BEAT));
    let data = Data {
        info: VideoInfoRaw::new(),
        updates: updates.clone(),
        pending,
    };
    let _listener = stream
        .add_local_listener_with_user_data(data)
        .state_changed({
            let ml = mainloop.clone();
            move |_, d, _, new| {
                if let pw::stream::StreamState::Error(e) = new {
                    super::say(&d.updates, Update::Failed(e));
                    ml.quit();
                }
            }
        })
        .param_changed(|_, d, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            let ok = spa::param::format_utils::parse_format(param)
                .is_ok_and(|(t, s)| t == MediaType::Video && s == MediaSubtype::Raw);
            if ok && d.info.parse(param).is_err() {
                tracing::warn!("a video format that does not parse");
            }
        })
        .process(|stream, d| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let size = d.info.size();
            let Some(format) = pixel_format(d.info.format()) else {
                return;
            };
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let chunk = data.chunk();
            let offset = usize::try_from(chunk.offset()).unwrap_or(0);
            let stride = match usize::try_from(chunk.stride()) {
                Ok(s) if s > 0 => s,
                _ => usize::try_from(size.width)
                    .unwrap_or(0)
                    .saturating_mul(BYTES),
            };
            let Some(bytes) = data.data().and_then(|b| b.get(offset..)) else {
                return;
            };
            if let Some(frame) = decimate(bytes, size.width, size.height, stride, format, MAX_WIDTH)
            {
                *d.pending.borrow_mut() = Some(frame);
            }
        })
        .register()?;

    let values = enum_format()?;
    let mut params = [Pod::from_bytes(&values).ok_or(pw::Error::CreationFailed)?];
    stream.connect(
        spa::utils::Direction::Input,
        Some(node),
        pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    mainloop.run();
    Ok(())
}

fn pixel_format(f: VideoFormat) -> Option<PixelFormat> {
    match f {
        VideoFormat::BGRx => Some(PixelFormat::Bgrx),
        VideoFormat::BGRA => Some(PixelFormat::Bgra),
        VideoFormat::RGBx => Some(PixelFormat::Rgbx),
        VideoFormat::RGBA => Some(PixelFormat::Rgba),
        _ => None,
    }
}

/// What we can read: raw video, four bytes a pixel, any size, any rate.
fn enum_format() -> Result<Vec<u8>, pw::Error> {
    let obj = pw::spa::pod::object!(
        pw::spa::utils::SpaTypes::ObjectParamFormat,
        pw::spa::param::ParamType::EnumFormat,
        pw::spa::pod::property!(FormatProperties::MediaType, Id, MediaType::Video),
        pw::spa::pod::property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
        pw::spa::pod::property!(
            FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::BGRx,
            VideoFormat::BGRx,
            VideoFormat::BGRA,
            VideoFormat::RGBx,
            VideoFormat::RGBA,
        ),
        pw::spa::pod::property!(
            FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            pw::spa::utils::Rectangle {
                width: 640,
                height: 400
            },
            pw::spa::utils::Rectangle {
                width: 1,
                height: 1
            },
            pw::spa::utils::Rectangle {
                width: 8192,
                height: 8192
            }
        ),
        pw::spa::pod::property!(
            FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            pw::spa::utils::Fraction { num: 10, denom: 1 },
            pw::spa::utils::Fraction { num: 0, denom: 1 },
            pw::spa::utils::Fraction { num: 60, denom: 1 }
        ),
    );
    let (cursor, _) = pw::spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &pw::spa::pod::Value::Object(obj),
    )
    .map_err(|e| {
        tracing::warn!("the format request does not serialise: {e:?}");
        pw::Error::CreationFailed
    })?;
    Ok(cursor.into_inner())
}
