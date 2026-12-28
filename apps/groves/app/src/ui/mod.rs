//! Groves user interface. Presentation presents: the components here map the
//! view models of `groves-core` to widgets and widget events to messages;
//! the lifecycle machine and the engine decide and act.

mod app;
mod channel;
mod dbus;
mod detail;
mod dialogs;
mod entry;
mod fonts;
mod open;
mod style;
mod widgets;
mod worker;

pub use app::run;
