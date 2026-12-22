//! The client's signatures are the interface's, as `dev.alderlinux.Groves1.xml`
//! writes them, and a real Groves service passes the same conformance suite as
//! the fake (run by the `groves-e2e` job).

use groves_client::{GroveClient, METHODS, SIGNALS};
use groves_core::{conformance, location::Roots};

const XML: &str = include_str!("../../../../apps/groves/data/dev.alderlinux.Groves1.xml");

/// `(member, "in" or "out" signature)` per method and signal, read from the
/// description without an XML library: comments are dropped, then tags are
/// walked in order.
type Described = (Vec<(String, String, String)>, Vec<(String, String)>);

fn described() -> Described {
    let mut text = XML.to_owned();
    while let Some(s) = text.find("<!--") {
        let e = text[s..].find("-->").map_or(text.len(), |e| s + e + 3);
        text.replace_range(s..e, "");
    }
    let attr = |tag: &str, key: &str| -> String {
        let k = format!("{key}=\"");
        tag.find(&k)
            .and_then(|i| tag.get(i + k.len()..))
            .and_then(|r| r.split('"').next())
            .unwrap_or_default()
            .to_owned()
    };
    let (mut methods, mut signals) = (Vec::new(), Vec::new());
    let mut current: Option<(bool, String)> = None; // (is_method, name)
    for tag in text.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or_default();
        if tag.starts_with("method ") {
            current = Some((true, attr(tag, "name")));
            methods.push((attr(tag, "name"), String::new(), String::new()));
        } else if tag.starts_with("signal ") {
            current = Some((false, attr(tag, "name")));
            signals.push((attr(tag, "name"), String::new()));
        } else if tag.starts_with("arg ") {
            let ty = attr(tag, "type");
            match &current {
                Some((true, _)) => {
                    if let Some(m) = methods.last_mut() {
                        if attr(tag, "direction") == "in" {
                            m.1.push_str(&ty);
                        } else {
                            m.2.push_str(&ty);
                        }
                    }
                }
                Some((false, _)) => {
                    if let Some(s) = signals.last_mut() {
                        s.1.push_str(&ty);
                    }
                }
                None => {}
            }
        } else if tag.starts_with("/method") || tag.starts_with("/signal") {
            current = None;
        }
    }
    (methods, signals)
}

#[test]
fn methods_and_signals_match_the_interface_description() {
    let (methods, signals) = described();
    for (name, input, output) in METHODS {
        assert!(
            methods.contains(&(name.to_owned(), input.to_owned(), output.to_owned())),
            "{name}({input}) -> {output} is in the description: {methods:?}"
        );
    }
    for (name, args) in SIGNALS {
        assert!(
            signals.contains(&(name.to_owned(), args.to_owned())),
            "{name}({args}) is in the description: {signals:?}"
        );
    }
}

/// Against a running Groves on the session bus; the `groves-e2e` job runs it.
#[test]
#[ignore = "needs a running Groves on the session bus"]
fn a_real_service_passes_the_conformance_suite() {
    let home = std::env::var("HOME").expect("HOME");
    let roots = Roots {
        home: home.clone().into(),
        groves: std::path::Path::new(&home).join("Groves"),
    };
    let client = GroveClient::connect(roots.clone()).expect("the session bus");
    assert_eq!(conformance::universal(&client, &roots.groves), Ok(()));
    // Version 3 (#349): one row for each listed grove, a cgroup only while it runs.
    assert_eq!(conformance::resources(&client), Ok(()));
}
