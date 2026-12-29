//! Nominal types shared by everything Alder writes.
//!
//! Identifiers and units are never bare integers or strings (docs/engineering.md, "Nominal
//! types"). Parse at the edge, carry the type inward. Core tier: no I/O, no dependencies, no
//! clock; every constructor that can fail returns a typed error and none panics.
//!
//! - [`ids`]: [`AppId`], [`Epoch`], [`WindowId`], [`DesktopId`], [`OutputId`], [`NotificationId`].
//!   A compositor handle carries the [`Epoch`] of the connection that issued it, so a handle from
//!   a dead connection is a different value from any handle of the live one.
//! - [`image`]: [`ImageDigest`], [`ImageRef`], [`Version`].
//! - [`quantity`]: how sizes, rates, durations, ages and days are printed, once, for every app.
//! - [`units`]: [`Logical`], [`Physical`], [`Scale`], [`Bytes`], [`Millis`].

pub mod daylight;
pub mod ids;
pub mod image;
pub mod quantity;
pub mod units;

pub use ids::{AppId, DesktopId, Epoch, NotificationId, OutputId, WindowId};
pub use image::{ImageDigest, ImageRef, ParseError, Version};
pub use quantity::{
    Form, Percent, Power, Rate, Temperature, TemperatureUnit, Timestamp, UtcOffset,
};
pub use units::{Bytes, Logical, Millis, Physical, Scale};

#[cfg(test)]
mod tests;
