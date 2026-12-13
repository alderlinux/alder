//! Read the port in its own order. A change carries neither the home nor the
//! position of a new grove, so it invalidates the list rather than patching it.
use std::{path::PathBuf, rc::Rc};

use alder_fileops::Path;
use alder_view::{Dye, Monogram};
use groves_core::{
    curated::Tile,
    location::Roots,
    port::{GroveInfo, GroveState, Groves, PortError, Subscription},
};

use crate::Grove;

/// Both the path field and the Open offer use the same host roots.
pub fn roots(home: &Path) -> Roots {
    let home = PathBuf::from(home.to_string());
    Roots {
        groves: home.join("Groves"),
        home,
    }
}

fn place(info: GroveInfo) -> Result<Grove, PortError> {
    let home = info
        .home
        .to_str()
        .ok_or_else(|| PortError::Malformed("non-UTF-8 grove home".into()))?;
    Ok(Grove {
        name: info.name,
        home: Path::parse(home).map_err(|e| PortError::Malformed(e.to_string()))?,
        monogram: Monogram::new(info.monogram).map_err(|e| PortError::Malformed(e.to_string()))?,
        dye: match info.dye {
            Tile::Ochre => Dye::Ochre,
            Tile::Fen => Dye::Fen,
            Tile::Slate => Dye::Slate,
            Tile::Clay => Dye::Clay,
            Tile::Moss => Dye::Moss,
            Tile::Heather => Dye::Heather,
        },
        running: matches!(info.state, GroveState::Running | GroveState::Updating),
    })
}

/// An unavailable service is not a known count of zero.
///
/// # Errors
/// Propagates other port failures and malformed row data.
pub fn snapshot(port: &dyn Groves) -> Result<Option<Vec<Grove>>, PortError> {
    match port.list() {
        Ok(rows) => rows
            .into_iter()
            .map(place)
            .collect::<Result<_, _>>()
            .map(Some),
        Err(PortError::Unavailable(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Subscribe before the initial read, then send a complete snapshot on each
/// announcement. Dropping the returned guard ends delivery.
#[must_use]
pub fn follow(
    port: Rc<dyn Groves>,
    receive: impl Fn(Result<Option<Vec<Grove>>, PortError>) + 'static,
) -> Subscription {
    let service = port.clone();
    let refresh = Rc::new(move || receive(snapshot(service.as_ref())));
    let notify = refresh.clone();
    let guard = port.watch(Box::new(move |_| notify()));
    refresh();
    guard
}
