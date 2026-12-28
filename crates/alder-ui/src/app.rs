//! Shared bootstrap helpers for Alder's GTK 4 / libadwaita apps (#1532):
//! common CLI flags (`--scheme`, `--fixture`, `--gapplication-service`), stylesheet + icon setup,
//! and single-instance door argument forwarding over `GAction`.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use gtk4::gio::{self, prelude::*};
use gtk4::glib::{self, VariantTy};

use crate::{AppScheme, install_app_stylesheet, widgets};

/// The standard `GAction` name used by Alder apps to hand door arguments to a running instance.
pub const DOOR_ACTION: &str = "door";

type DoorPayload = Vec<Vec<u8>>;

/// Parses a `--scheme` flag value consistently across all Alder apps.
pub fn parse_scheme(value: &str) -> Result<AppScheme, String> {
    match value {
        "system" => Ok(AppScheme::System),
        "light" => Ok(AppScheme::Light),
        "dark" | "charcoal" => Ok(AppScheme::Dark),
        _ => Err("--scheme requires system, light, dark or charcoal".to_owned()),
    }
}

/// Common startup flags shared by Alder apps, with any app-specific arguments left in `rest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonArgs {
    /// Requested appearance scheme (defaults to [`AppScheme::System`]).
    pub scheme: AppScheme,
    /// Optional `--fixture <name>` when `allow_fixture` is enabled.
    pub fixture: Option<String>,
    /// Whether `--gapplication-service` was passed.
    pub service: bool,
    /// Remaining arguments (such as door flags or file paths) in their original order.
    pub rest: Vec<OsString>,
}

/// Extracts `--scheme`, `--gapplication-service`, and (when `allow_fixture` is true) `--fixture`
/// from `args`, leaving app-specific arguments intact in [`CommonArgs::rest`].
pub fn parse_common_args(args: &[OsString], allow_fixture: bool) -> Result<CommonArgs, String> {
    let mut scheme = AppScheme::System;
    let mut fixture = None;
    let mut service = false;
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--scheme") => {
                let value = it.next().and_then(|v| v.to_str()).ok_or_else(|| {
                    "--scheme requires system, light, dark or charcoal".to_owned()
                })?;
                scheme = parse_scheme(value)?;
            }
            Some("--fixture") if allow_fixture => {
                if fixture.is_some() {
                    return Err("specify only one fixture".to_owned());
                }
                let name = it
                    .next()
                    .and_then(|v| v.to_str())
                    .ok_or_else(|| "missing fixture name".to_owned())?;
                fixture = Some(name.to_owned());
            }
            Some("--gapplication-service") => service = true,
            _ => rest.push(arg.clone()),
        }
    }
    Ok(CommonArgs {
        scheme,
        fixture,
        service,
        rest,
    })
}

/// Installs Alder's app stylesheet for `scheme` and registers the development icon theme path.
/// Call once during `startup` before creating the first window.
pub fn install(scheme: AppScheme) -> bool {
    let ok = install_app_stylesheet(scheme);
    widgets::register_dev_icons();
    ok
}

/// Encodes raw OS arguments as a GLib `aay` variant for single-instance door forwarding.
pub fn encode_door_args(args: &[OsString]) -> glib::Variant {
    let payload: DoorPayload = args.iter().map(|a| a.as_bytes().to_vec()).collect();
    payload.to_variant()
}

/// Decodes a GLib `aay` variant produced by [`encode_door_args`].
pub fn decode_door_args(variant: &glib::Variant) -> Option<Vec<OsString>> {
    Some(
        variant
            .get::<DoorPayload>()?
            .into_iter()
            .map(OsString::from_vec)
            .collect(),
    )
}

/// Registers the single-instance door `GAction` on `app` so a second invocation's arguments arrive
/// in `on_args`.
pub fn install_door_action(
    app: &impl ActionMapExt,
    on_args: impl Fn(Vec<OsString>) + 'static,
) -> gio::SimpleAction {
    let action = gio::SimpleAction::new(DOOR_ACTION, Some(VariantTy::BYTE_STRING_ARRAY));
    action.connect_activate(move |_, param| {
        if let Some(args) = param.and_then(decode_door_args) {
            on_args(args);
        }
    });
    app.add_action(&action);
    action
}

/// Sends `args` to the primary instance via [`DOOR_ACTION`].
pub fn forward_door(app: &impl ActionGroupExt, args: &[OsString]) {
    app.activate_action(DOOR_ACTION, Some(&encode_door_args(args)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_scheme_fixture_service_and_preserves_rest() {
        let parsed = parse_common_args(
            &os(&[
                "--scheme",
                "charcoal",
                "--fixture",
                "empty",
                "--folder",
                "/tmp",
            ]),
            true,
        )
        .unwrap();
        assert_eq!(parsed.scheme, AppScheme::Dark);
        assert_eq!(parsed.fixture.as_deref(), Some("empty"));
        assert!(!parsed.service);
        assert_eq!(parsed.rest, os(&["--folder", "/tmp"]));
    }

    #[test]
    fn rejects_bad_scheme_and_duplicate_fixture() {
        assert!(parse_scheme("neon").is_err());
        assert!(parse_common_args(&os(&["--scheme"]), false).is_err());
        assert!(parse_common_args(&os(&["--fixture", "a", "--fixture", "b"]), true).is_err());
    }

    #[test]
    fn door_args_round_trip_through_variant() {
        let args = os(&["--folder", "/home/user/Projects", "--show", "/tmp/a"]);
        let encoded = encode_door_args(&args);
        assert_eq!(decode_door_args(&encoded), Some(args));
    }
}
