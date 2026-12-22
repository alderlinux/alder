//! The connected displays as KScreen reports them. Plasma 6 has no display service on the bus:
//! `kscreen-doctor` is its command for reading and applying a configuration.

use std::process::Command;

use serde_json::Value;

/// libkscreen's output type for a built-in panel.
const PANEL: u64 = 7;

/// One resolution at one rate, under KScreen's name for it (`1920x1200@60`). The name, not the
/// numeric id, is what stays the same from one start of the session to the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mode {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub millihertz: u32,
}

/// One connected display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub name: String,
    pub built_in: bool,
    pub enabled: bool,
    pub mode: String,
    pub modes: Vec<Mode>,
    pub preferred: Option<String>,
    pub x: i32,
    pub y: i32,
    /// The scale in thousandths.
    pub scale: u32,
    pub priority: u32,
    /// The name of the display this one mirrors.
    pub mirrors: Option<String>,
}

fn number(value: &Value, key: &str) -> Option<u32> {
    u32::try_from(value.get(key)?.as_u64()?).ok()
}

fn thousandths(value: &Value, key: &str) -> Option<u32> {
    let thousandths = (value.get(key)?.as_f64()? * 1000.0).round();
    let fits = (0.0..=f64::from(u32::MAX)).contains(&thousandths);
    fits.then_some(thousandths as u32)
}

fn mode(value: &Value) -> Option<Mode> {
    let size = value.get("size")?;
    Some(Mode {
        name: value.get("name")?.as_str()?.to_owned(),
        width: number(size, "width")?,
        height: number(size, "height")?,
        millihertz: thousandths(value, "refreshRate")?,
    })
}

/// What `kscreen-doctor -j` printed, as the connected displays; `None` when it is not that.
pub fn parse(json: &str) -> Option<Vec<Screen>> {
    let root: Value = serde_json::from_str(json).ok()?;
    let outputs: Vec<&Value> = root
        .get("outputs")?
        .as_array()?
        .iter()
        .filter(|o| o.get("connected").and_then(Value::as_bool) == Some(true))
        .collect();
    let name_of = |id: u64| {
        outputs
            .iter()
            .find(|o| o.get("id").and_then(Value::as_u64) == Some(id))
            .and_then(|o| o.get("name")?.as_str())
            .map(str::to_owned)
    };
    let mut screens: Vec<Screen> = outputs
        .iter()
        .filter_map(|o| {
            let modes = o.get("modes")?.as_array()?;
            let named = |id: &Value| {
                modes
                    .iter()
                    .find(|m| m.get("id") == Some(id))
                    .and_then(|m| m.get("name")?.as_str())
                    .map(str::to_owned)
            };
            let mut listed: Vec<Mode> = Vec::new();
            // Two modes may round to one name; KScreen takes the first, so only it is offered.
            for found in modes.iter().filter_map(mode) {
                if listed.iter().all(|m| m.name != found.name) {
                    listed.push(found);
                }
            }
            let name = o.get("name")?.as_str()?.to_owned();
            let position = o.get("pos")?;
            let at = |key| i32::try_from(position.get(key)?.as_i64()?).ok();
            Some(Screen {
                built_in: o.get("type").and_then(Value::as_u64) == Some(PANEL)
                    || ["eDP", "LVDS", "DSI"].iter().any(|p| name.starts_with(p)),
                enabled: o.get("enabled")?.as_bool()?,
                mode: o.get("currentModeId").and_then(named).unwrap_or_default(),
                modes: listed,
                preferred: o
                    .get("preferredModes")
                    .and_then(|p| p.get(0))
                    .and_then(named),
                x: at("x")?,
                y: at("y")?,
                scale: thousandths(o, "scale")?,
                priority: number(o, "priority").unwrap_or(0),
                mirrors: o
                    .get("replicationSource")
                    .and_then(Value::as_u64)
                    .filter(|&id| id != 0)
                    .and_then(name_of),
                name,
            })
        })
        .collect();
    screens.sort_by(|a, b| (!a.built_in, &a.name).cmp(&(!b.built_in, &b.name)));
    Some(screens)
}

/// Asks KScreen for the connected displays.
pub fn read() -> Option<Vec<Screen>> {
    let output = Command::new("kscreen-doctor").arg("-j").output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse(std::str::from_utf8(&output.stdout).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"outputs":[
      {"id":2,"name":"DP-1","connected":true,"enabled":true,"currentModeId":"1",
       "pos":{"x":1536,"y":0},"scale":1.25,"priority":1,"replicationSource":3,"type":14,
       "preferredModes":["1"],
       "modes":[{"id":"1","name":"2560x1440@60","refreshRate":59.951,"size":{"width":2560,"height":1440}}]},
      {"id":3,"name":"eDP-1","connected":true,"enabled":true,"currentModeId":"7",
       "pos":{"x":0,"y":192},"scale":1,"priority":2,"replicationSource":0,"type":7,"modes":[]},
      {"id":4,"name":"HDMI-A-1","connected":false}
    ]}"#;

    #[test]
    fn the_connected_displays_the_panel_first() {
        let screens = parse(JSON).unwrap();
        assert_eq!(
            screens.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["eDP-1", "DP-1"]
        );
        let external = screens.last().unwrap();
        assert_eq!(external.mirrors.as_deref(), Some("eDP-1"));
        assert_eq!((external.scale, external.x), (1250, 1536));
        assert_eq!(external.modes.first().unwrap().millihertz, 59_951);
        assert_eq!(external.mode, "2560x1440@60");
        assert_eq!(external.preferred.as_deref(), Some("2560x1440@60"));
        assert!(parse("Output: 1").is_none());
    }
}
