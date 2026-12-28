//! `alder-backupd`: the one process that copies Home to a backup and back. [`engine::Engine`] is
//! the real `Backup`; the binary exports it as `dev.alderlinux.Backup1` and starts a run when the
//! chosen drive is connected.

pub mod engine;
pub mod fs;
pub mod groves;
pub mod settings;
