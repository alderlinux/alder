//! A Bluetooth audio device as the sound server has it (#417): its card's profiles, which of them
//! is in force, and the codec music goes over. Through `pactl`, as [`crate::sound`] does.

use std::process::Command;

use serde_json::Value;

/// One profile of a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardProfile {
    /// `a2dp-sink`, `a2dp-sink-aac`, `headset-head-unit`.
    pub name: String,
    /// "High Fidelity Playback (A2DP Sink, codec LDAC)".
    pub description: String,
    /// The device and this computer both support it.
    pub available: bool,
}

/// A Bluetooth card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// `bluez_card.AA_BB_CC_DD_EE_FF`.
    pub name: String,
    /// The device's address, `AA:BB:CC:DD:EE:FF`.
    pub address: String,
    /// The profile in force.
    pub active: String,
    /// Every profile it offers.
    pub profiles: Vec<CardProfile>,
    /// The codec its output uses now, in PipeWire's word (`ldac`, `sbc_xq`).
    pub codec: Option<String>,
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn prop<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get("properties").map_or("", |p| text(p, key))
}

fn array(json: &str) -> Vec<Value> {
    match serde_json::from_str::<Value>(json) {
        Ok(Value::Array(values)) => values,
        _ => Vec::new(),
    }
}

/// The Bluetooth cards in `pactl --format=json list cards` and `list sinks`.
pub fn parse(cards: &str, sinks: &str) -> Vec<Card> {
    let sinks = array(sinks);
    array(cards)
        .iter()
        .filter_map(|card| {
            let name = text(card, "name");
            let under = name.strip_prefix("bluez_card.")?;
            let address = under.replace('_', ":");
            let profiles = card
                .get("profiles")
                .and_then(Value::as_object)
                .map(|all| {
                    all.iter()
                        .map(|(name, profile)| CardProfile {
                            name: name.clone(),
                            description: text(profile, "description").to_owned(),
                            available: profile
                                .get("available")
                                .and_then(Value::as_bool)
                                .unwrap_or(true),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let codec = sinks
                .iter()
                .filter(|sink| text(sink, "name").starts_with(&format!("bluez_output.{under}")))
                .map(|sink| prop(sink, "api.bluez5.codec"))
                .find(|codec| !codec.is_empty())
                .map(str::to_owned);
            Some(Card {
                name: name.to_owned(),
                address,
                active: text(card, "active_profile").to_owned(),
                profiles,
                codec,
            })
        })
        .collect()
}

fn pactl(what: &str) -> String {
    Command::new("pactl")
        .env("LC_NUMERIC", "C")
        .args(["--format=json", "list", what])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// The cards now.
pub fn read() -> Vec<Card> {
    parse(&pactl("cards"), &pactl("sinks"))
}

/// Puts a card on a profile.
pub fn set_profile(card: &str, profile: &str) -> bool {
    Command::new("pactl")
        .args(["set-card-profile", card, profile])
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_found_by_its_address_with_the_codec_of_its_output() {
        let cards = r#"[{"name":"alsa_card.pci","profiles":{}},
          {"name":"bluez_card.00_11_22_33_44_55","active_profile":"a2dp-sink",
           "profiles":{"a2dp-sink":{"description":"codec LDAC","available":true},
                       "a2dp-sink-sbc":{"description":"codec SBC","available":false}}}]"#;
        let sinks = r#"[{"name":"bluez_output.00_11_22_33_44_55.1",
          "properties":{"api.bluez5.codec":"ldac"}}]"#;
        let found = parse(cards, sinks);
        let [card] = found.as_slice() else {
            panic!("{found:?}");
        };
        assert_eq!(card.address, "00:11:22:33:44:55");
        assert_eq!(card.codec.as_deref(), Some("ldac"));
        assert_eq!(card.profiles.iter().filter(|p| p.available).count(), 1);
        assert!(parse("not json", "").is_empty());
    }
}
