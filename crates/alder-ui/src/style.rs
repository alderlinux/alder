//! An app window follows the desk: the Settings portal's colour scheme and accent, read once and
//! again whenever either changes. This is the kit's one contact with the world for styling; what the
//! values mean is decided by [`appearance_from`], which touches nothing.

use alder_tokens::Tokens;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;

use crate::appearance::Appearance;

const NAMESPACE: &str = "org.freedesktop.appearance";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const IFACE: &str = "org.freedesktop.portal.Settings";

/// The appearance the portal's two values mean: scheme 1 is dark, anything else light (0 is "no
/// preference", 2 is light); the accent is the nearest of the tokens' accents, compared in the
/// colours of the chosen scheme.
pub fn appearance_from(
    tokens: &Tokens,
    scheme: u32,
    accent: Option<(f64, f64, f64)>,
) -> Appearance {
    let dark = scheme == 1;
    let (names, default) = tokens.accent_names();
    let want = accent.map(|(r, g, b)| [r * 255.0, g * 255.0, b * 255.0]);
    let distance = |name: &str| -> f64 {
        let Some(((light, darker), [r, g, b])) = tokens.accent(name).zip(want) else {
            return f64::MAX;
        };
        let c = if dark { darker } else { light };
        let d = |a: u8, b: f64| (f64::from(a) - b).powi(2);
        d(c.r, r) + d(c.g, g) + d(c.b, b)
    };
    let best = names
        .iter()
        .copied()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .filter(|n| distance(n) < f64::MAX)
        .unwrap_or(default);
    Appearance {
        style: if dark { "dark" } else { "light" }.into(),
        accent: best.to_owned(),
    }
}

/// The portal's current colour scheme and accent, or `None` when there is no portal.
pub fn current(tokens: &Tokens) -> Option<Appearance> {
    let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    let reply = conn
        .call_sync(
            Some(PORTAL),
            PATH,
            IFACE,
            "ReadAll",
            Some(&(vec![NAMESPACE],).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            500,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let (all,): (
        std::collections::HashMap<String, std::collections::HashMap<String, glib::Variant>>,
    ) = reply.get()?;
    let ns = all.get(NAMESPACE)?;
    let scheme = ns
        .get("color-scheme")
        .and_then(|v| v.get::<u32>())
        .unwrap_or(0);
    let accent = ns
        .get("accent-color")
        .and_then(|v| v.get::<(f64, f64, f64)>());
    Some(appearance_from(tokens, scheme, accent))
}

/// Calls `on_change` on the main loop with the new appearance each time the portal reports a
/// change of the colour scheme or the accent. The subscription lasts for the process.
pub fn watch(on_change: impl Fn(Appearance) + 'static) {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let id = conn.signal_subscribe(
        Some(PORTAL),
        Some(IFACE),
        Some("SettingChanged"),
        Some(PATH),
        Some(NAMESPACE),
        gio::DBusSignalFlags::MATCH_ARG0_NAMESPACE,
        move |_conn, _sender, _path, _iface, _signal, _params| {
            if let Ok(tokens) = Tokens::load()
                && let Some(a) = current(&tokens)
            {
                on_change(a);
            }
        },
    );
    std::mem::forget(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scheme_picks_light_or_charcoal_and_nothing_else() {
        let t = Tokens::load().unwrap();
        assert_eq!(appearance_from(&t, 1, None).style, "dark");
        assert_eq!(appearance_from(&t, 2, None).style, "light");
        assert_eq!(appearance_from(&t, 0, None).style, "light");
    }

    #[test]
    fn the_accent_is_the_nearest_of_the_tokens_accents() {
        let t = Tokens::load().unwrap();
        let (names, default) = t.accent_names();
        assert_eq!(appearance_from(&t, 2, None).accent, default);
        for name in names {
            let (light, dark) = t.accent(name).unwrap();
            for (scheme, c) in [(2, light), (1, dark)] {
                let rgb = (
                    f64::from(c.r) / 255.0,
                    f64::from(c.g) / 255.0,
                    f64::from(c.b) / 255.0,
                );
                assert_eq!(appearance_from(&t, scheme, Some(rgb)).accent, name);
            }
        }
    }
}
