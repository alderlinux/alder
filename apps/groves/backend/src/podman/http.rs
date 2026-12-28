//! Just enough HTTP/1.1 for a local Unix socket: one request per connection,
//! `Connection: close`, bodies framed by Content-Length, chunking or EOF.

use crate::podman::error::Error;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// An IO error from connecting, writing the request or reading the first byte of the reply:
/// if the peer went away (refused, reset, closed), no reply was seen ([`Error::NoResponse`]).
fn before_any_reply(e: std::io::Error) -> Error {
    use std::io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionRefused, ConnectionReset};
    match e.kind() {
        BrokenPipe | ConnectionAborted | ConnectionRefused | ConnectionReset => Error::NoResponse,
        _ => Error::Io(e),
    }
}

/// A response whose body is still on the wire.
pub(crate) struct Response {
    pub status: u16,
    pub body: Body,
}

enum Framing {
    Length(u64),
    Chunked { left: u64, done: bool },
    UntilClose,
}

/// The body, as a reader.
pub(crate) struct Body {
    inner: BufReader<UnixStream>,
    framing: Framing,
}

pub(crate) fn request(
    socket: &Path,
    method: &str,
    target: &str,
    body: Option<&[u8]>,
    read_timeout: Option<Duration>,
) -> Result<Response, Error> {
    let mut stream = UnixStream::connect(socket).map_err(before_any_reply)?;
    stream.set_read_timeout(read_timeout)?;
    let mut head = format!(
        "{method} {target} HTTP/1.1\r\nHost: d\r\nConnection: close\r\nUser-Agent: groves\r\n"
    );
    if let Some(b) = body {
        head.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            b.len()
        ));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .map_err(before_any_reply)?;
    if let Some(b) = body {
        stream.write_all(b).map_err(before_any_reply)?;
    }
    stream.flush().map_err(before_any_reply)?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    // An end of file or a reset before the first byte is "no reply", not a bad one.
    match reader.read_line(&mut line) {
        Ok(0) => return Err(Error::NoResponse),
        Ok(_) => {}
        Err(e) => return Err(before_any_reply(e)),
    }
    let status = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| Error::Protocol(format!("bad status line {line:?}")))?;
    let mut length = None;
    let mut chunked = false;
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let value = v.trim();
            if key == "content-length" {
                length = value.parse::<u64>().ok();
            } else if key == "transfer-encoding" && value.eq_ignore_ascii_case("chunked") {
                chunked = true;
            }
        }
    }
    let framing = if status == 204 || status == 304 {
        Framing::Length(0)
    } else if chunked {
        Framing::Chunked {
            left: 0,
            done: false,
        }
    } else if let Some(n) = length {
        Framing::Length(n)
    } else {
        Framing::UntilClose
    };
    Ok(Response {
        status,
        body: Body {
            inner: reader,
            framing,
        },
    })
}

/// Start a request and take over the connection (`Connection: Upgrade`), as
/// Podman's exec does for a terminal: after the response head (101 or 200)
/// the socket carries raw bytes both ways. The head is read a byte at a time
/// so nothing of the stream is consumed with it.
pub(crate) fn upgrade(socket: &Path, target: &str, body: &[u8]) -> Result<UnixStream, Error> {
    let mut stream = UnixStream::connect(socket)?;
    let head = format!(
        "POST {target} HTTP/1.1\r\nHost: d\r\nConnection: Upgrade\r\nUpgrade: tcp\r\nUser-Agent: groves\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    let mut raw = Vec::new();
    let mut byte = [0u8; 1];
    while !raw.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte)? == 0 {
            return Err(Error::Protocol(
                "connection closed before the response".into(),
            ));
        }
        raw.push(byte[0]);
        if raw.len() > 16 * 1024 {
            return Err(Error::Protocol("response head too long".into()));
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| Error::Protocol(format!("bad status line {text:?}")))?;
    if status >= 400 {
        let mut rest = Vec::new();
        // Best effort: the error body, if the server sent one before closing.
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        #[expect(
            clippy::let_underscore_must_use,
            reason = "the error body is best effort"
        )]
        let _ = stream.read_to_end(&mut rest);
        return Err(Error::Api {
            status,
            message: String::from_utf8_lossy(&rest).into_owned(),
        });
    }
    Ok(stream)
}

impl Read for Body {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match &mut self.framing {
            Framing::Length(left) => {
                if *left == 0 || buf.is_empty() {
                    return Ok(0);
                }
                let want = usize::try_from((*left).min(buf.len() as u64)).unwrap_or(buf.len());
                let got = self.inner.read(buf.get_mut(..want).unwrap_or(&mut []))?;
                *left = left.saturating_sub(got as u64);
                Ok(got)
            }
            Framing::UntilClose => self.inner.read(buf),
            Framing::Chunked { left, done } => {
                if *done || buf.is_empty() {
                    return Ok(0);
                }
                if *left == 0 {
                    let mut size_line = String::new();
                    if self.inner.read_line(&mut size_line)? == 0 {
                        *done = true;
                        return Ok(0);
                    }
                    let size_text = size_line.trim().split(';').next().unwrap_or("0");
                    let size = u64::from_str_radix(size_text, 16).map_err(|e| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            format!("bad chunk size: {e}"),
                        )
                    })?;
                    if size == 0 {
                        *done = true;
                        // Trailer: consume the final empty line, ignore errors at EOF.
                        let mut end = String::new();
                        self.inner.read_line(&mut end)?;
                        return Ok(0);
                    }
                    *left = size;
                }
                let want = usize::try_from((*left).min(buf.len() as u64)).unwrap_or(buf.len());
                let got = self.inner.read(buf.get_mut(..want).unwrap_or(&mut []))?;
                *left = left.saturating_sub(got as u64);
                if *left == 0 {
                    let mut crlf = [0u8; 2];
                    self.inner.read_exact(&mut crlf)?;
                }
                Ok(got)
            }
        }
    }
}

impl Body {
    /// Read everything.
    pub fn read_all(&mut self) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        self.read_to_end(&mut out)?;
        Ok(out)
    }

    /// Read one `\n`-terminated line; `Ok(None)` at the end. A read timeout
    /// surfaces as `Ok(Some(Tick))`, so callers can check a stop flag.
    pub fn read_line_or_tick(&mut self, pending: &mut Vec<u8>) -> Result<Line, Error> {
        let mut byte = [0u8; 1];
        loop {
            match self.read(&mut byte) {
                Ok(0) => {
                    if pending.is_empty() {
                        return Ok(Line::End);
                    }
                    let line = std::mem::take(pending);
                    return Ok(Line::Text(String::from_utf8_lossy(&line).into_owned()));
                }
                Ok(_) => {
                    if byte[0] == b'\n' {
                        let line = std::mem::take(pending);
                        return Ok(Line::Text(String::from_utf8_lossy(&line).into_owned()));
                    }
                    pending.push(byte[0]);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(Line::Tick);
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
}

/// One step of reading a line stream.
pub(crate) enum Line {
    Text(String),
    Tick,
    End,
}

/// Percent-encode a query value.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
