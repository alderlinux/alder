//! Scripted Groves identities and limits; process counters are separate.
use std::num::NonZeroU64;

use groves_core::fake::FakeGroves;
use groves_core::kernel::GroveName;
use groves_core::port::{GroveResources, Groves, MilliCores, Row};

use crate::Directory;

pub(super) fn script(building: bool) -> Option<Directory> {
    let port = service(building, false)?;
    Directory::join(port.list().ok()?, port.resources().ok()?)
}

pub(super) fn service(building: bool, apps: bool) -> Option<FakeGroves> {
    let row = |name: &str, image: &str, state: &str| Row {
        name: name.into(),
        image: image.into(),
        state: state.into(),
        updates: -1,
        is_default: false,
    };
    let mut rows = vec![
        row(
            "rust",
            "registry.fedoraproject.org/fedora-toolbox:45",
            "running",
        ),
        row("work", "quay.io/toolbx/ubuntu-toolbox:26.04", "running"),
    ];
    if building {
        rows.push(row(
            "docs",
            "quay.io/toolbx-images/debian-toolbox:13",
            "stopped",
        ));
    }
    if apps {
        rows.push(row(
            "sandbox",
            "quay.io/toolbx-images/debian-toolbox:13",
            "stopped",
        ));
    }
    let port = FakeGroves::new("/Groves", &rows);
    port.set_limits(
        &GroveName::parse("rust").ok()?,
        MilliCores::new(6000),
        NonZeroU64::new(8_000_000_000),
    );
    Some(port)
}
