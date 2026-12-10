//! A small typed client for Podman's libpod REST API over the rootless Unix
//! socket (`$XDG_RUNTIME_DIR/podman/podman.sock`).
//!
//! Blocking and dependency-light on purpose: one `UnixStream` per request,
//! a hand-written HTTP/1.1 reader with chunked decoding, JSON by `serde_json`.
//! Streams (events, stats, pull, exec output) are read line by line or frame
//! by frame by a callback, on whatever thread the caller chooses, and stop
//! when the callback says so or a stop flag is set.
//!
//! Covered: version, info, list, inspect, create, start, stop, remove, image
//! list, pull with progress, events, stats and exec (output captured and
//! streamed). Not covered yet: the interactive exec terminal over a hijacked
//! connection (backlog #13) and limit updates.
//!
//! This is the *edge* of Groves: it creates the only authority (the socket).

mod client;
mod error;
mod http;

pub use client::{Client, ExecOutput, ExecSpec, HostInfo};
pub use error::Error;
pub use groves_core::wire;
