//! `dev.alderlinux.Backup1` at `/dev/alderlinux/Backup1`: the `Backup` port over the bus.
//!
//! Every value crosses as JSON text built by `alder_backup::wire`, so the two ends cannot drift.
//! Methods: `Settings`, `SetSettings(s)`, `Check(s)`, `Status`, `BackUpNow`, `Cancel`, `Find(s)`,
//! `PreviewRestore(t)`, `Restore(t, s)`; signal `Changed(s)` with `settings` or `status`. A
//! failure is the error name `dev.alderlinux.Backup1.Error` with the `BackupError` as its text.

mod client;
mod serve;

pub use client::Client;
pub use serve::{Served, serve};

pub const BUS_NAME: &str = "dev.alderlinux.Backup1";
pub const OBJECT_PATH: &str = "/dev/alderlinux/Backup1";
pub const INTERFACE: &str = "dev.alderlinux.Backup1";
pub const ERROR_NAME: &str = "dev.alderlinux.Backup1.Error";

pub(crate) const XML: &str = r#"<node>
  <interface name="dev.alderlinux.Backup1">
    <method name="Settings"><arg type="s" direction="out"/></method>
    <method name="SetSettings"><arg type="s" direction="in"/></method>
    <method name="Check"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
    <method name="Status"><arg type="s" direction="out"/></method>
    <method name="BackUpNow"/>
    <method name="Cancel"/>
    <method name="Find"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
    <method name="PreviewRestore"><arg type="t" direction="in"/><arg type="s" direction="out"/></method>
    <method name="Restore"><arg type="t" direction="in"/><arg type="s" direction="in"/></method>
    <signal name="Changed"><arg type="s"/></signal>
  </interface>
</node>"#;
