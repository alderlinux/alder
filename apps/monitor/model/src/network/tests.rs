use proptest::prelude::*;

use super::*;
use crate::{fixtures, overview::overview};

fn page(name: &str) -> NetworkPage {
    overview(&fixtures::network(name).unwrap())
        .network_page
        .unwrap()
}

#[test]
fn down_is_solid_up_dashed_and_the_sample_lists_who() {
    let p = page("network-connected");
    let l = p.shown(None).unwrap();
    assert_eq!(l.kind.as_str(), "Wi-Fi");
    assert_eq!(l.name.as_str(), "Fen 5 GHz");
    let chart = l.chart.as_ref().unwrap();
    assert!(!chart.lines[0].dashed && chart.lines[1].dashed);
    let who: Vec<_> = p.users.iter().map(|u| u.title.as_str()).collect();
    assert_eq!(who, ["Chrome", "rust", "work", "System"]);
}

#[test]
fn a_choice_is_followed_while_it_exists() {
    let p = page("network-several");
    assert_eq!(p.links.len(), 2);
    assert_eq!(p.shown(Some("enp0s31f6")).unwrap().kind.as_str(), "Wired");
    assert_eq!(
        p.shown(Some("gone0")).unwrap().interface,
        p.links[0].interface
    );
}

#[test]
fn a_connection_without_a_name_or_a_rate_claims_neither() {
    let l = link(&Traffic {
        interface: "enp1s0".into(),
        ..Traffic::default()
    })
    .unwrap();
    assert!(l.chart.is_none() && l.down.is_none() && l.up.is_none());
    assert_eq!(l.headline.as_str(), "Wired on enp1s0.");
}

proptest! {
    #[test]
    fn mn2_no_counter_no_figure(history in prop::collection::vec(any::<u64>(), 0..60)) {
        let l = link(&Traffic {
            interface: "wlan0".into(),
            down_history: history.clone(),
            up_history: history.clone(),
            ..Traffic::default()
        })
        .unwrap();
        prop_assert!(l.down.is_none());
        prop_assert_eq!(l.chart.is_none(), history.is_empty());
    }
}
