//! The `bootc status` parser.
//!
//! The documents in `fixtures/` are **written by hand, not captured**: their shape is bootc
//! 1.17.1's own schema (`bootc internals print-json-schema --of host`), and their states and
//! image digests are those the CI drill printed in run 51096540752 (its log has the
//! human-readable form only). The ostree checksums are placeholders.

use alder_update_core::{BootcStatus, Signature, StatusError};
use proptest::prelude::*;

fn digest(c: char) -> String {
    format!("sha256:{}", c.to_string().repeat(64))
}

fn entry(c: char) -> serde_json::Value {
    serde_json::json!({
        "image": {
            "image": {"image": "registry.example/alder:stable", "transport": "registry"},
            "imageDigest": digest(c),
            "architecture": "amd64",
            "version": "26.12"
        },
        "incompatible": false,
        "pinned": false
    })
}

fn document(status: serde_json::Value, signature: serde_json::Value) -> Vec<u8> {
    serde_json::json!({
        "apiVersion": "org.containers.bootc/v1",
        "kind": "BootcHost",
        "metadata": {"name": "host"},
        "spec": {"image": {
            "image": "registry.example/alder:stable",
            "transport": "registry",
            "signature": signature
        }},
        "status": status
    })
    .to_string()
    .into_bytes()
}

#[test]
fn every_field_is_read() {
    let bytes = document(
        serde_json::json!({
            "booted": entry('a'), "staged": entry('b'), "rollback": entry('c'),
            "rollbackQueued": true, "somethingNew": 1
        }),
        "containerPolicy".into(),
    );
    let status = BootcStatus::parse(&bytes).expect("a status");
    assert_eq!(status.booted.digest.as_str(), digest('a'));
    assert_eq!(status.booted.version.as_deref(), Some("26.12"));
    assert_eq!(
        status.staged.map(|d| d.digest.to_string()),
        Some(digest('b'))
    );
    assert_eq!(
        status.rollback.map(|d| d.digest.to_string()),
        Some(digest('c'))
    );
    assert!(status.rollback_queued);
    assert_eq!(status.signature, Signature::ContainerPolicy);
    assert_eq!(status.origin.map(|o| o.transport), Some("registry".into()));
}

#[test]
fn only_a_container_policy_counts_as_enforced() {
    for (value, want) in [
        (
            serde_json::json!("containerPolicy"),
            Signature::ContainerPolicy,
        ),
        (serde_json::json!("insecure"), Signature::Insecure),
        (
            serde_json::json!({"ostreeRemote": "x"}),
            Signature::OstreeRemote,
        ),
        (serde_json::json!("somethingElse"), Signature::Unrecorded),
        (serde_json::Value::Null, Signature::Unrecorded),
    ] {
        let status =
            BootcStatus::parse(&document(serde_json::json!({"booted": entry('a')}), value))
                .expect("a status");
        assert_eq!(status.signature, want);
        assert_eq!(
            status.reading().map(|r| r.policy_enforced),
            Some(want == Signature::ContainerPolicy)
        );
    }
}

/// A held back deployment does not take over at the next restart.
#[test]
fn a_download_only_deployment_is_not_staged() {
    let mut staged = entry('b');
    staged["downloadOnly"] = true.into();
    let bytes = document(
        serde_json::json!({"booted": entry('a'), "staged": staged}),
        "containerPolicy".into(),
    );
    assert_eq!(BootcStatus::parse(&bytes).map(|s| s.staged), Ok(None));
}

#[test]
fn what_is_not_a_status_is_refused_by_name() {
    let parse = |v: serde_json::Value| BootcStatus::parse(v.to_string().as_bytes());
    assert_eq!(BootcStatus::parse(b"{"), Err(StatusError::NotJson));
    assert_eq!(parse(serde_json::json!({})), Err(StatusError::NotBootcHost));
    let host = |status| {
        parse(serde_json::json!({
            "apiVersion": "org.containers.bootc/v1", "kind": "BootcHost", "status": status
        }))
    };
    assert_eq!(
        host(serde_json::json!({"booted": null})),
        Err(StatusError::NotBooted)
    );
    assert_eq!(
        host(serde_json::json!({"booted": {"image": {"imageDigest": "latest"}}})),
        Err(StatusError::BadField("imageDigest"))
    );
    assert_eq!(
        host(serde_json::json!({"booted": entry('a'), "rollbackQueued": "no"})),
        Err(StatusError::BadField("rollbackQueued"))
    );
    assert_eq!(
        host(serde_json::json!({"booted": entry('a'), "rollback": 3})),
        Err(StatusError::BadField("rollback"))
    );
}

/// Fragments that steer arbitrary input past the first checks.
fn arb_near() -> impl Strategy<Value = Vec<u8>> {
    let word = prop_oneof![
        Just("{"),
        Just("}"),
        Just("["),
        Just("]"),
        Just(":"),
        Just(","),
        Just("null"),
        Just("true"),
        Just("7"),
        Just("\"status\""),
        Just("\"spec\""),
        Just("\"booted\""),
        Just("\"staged\""),
        Just("\"image\""),
        Just("\"imageDigest\""),
        Just("\"signature\""),
    ];
    prop::collection::vec(word, 0..40).prop_map(|words| {
        format!(
            "{{\"apiVersion\":\"org.containers.bootc/v1\",\"kind\":\"BootcHost\",\"status\":{}}}",
            words.concat()
        )
        .into_bytes()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]
    #[test]
    fn parse_returns_for_any_bytes(bytes in prop_oneof![
        prop::collection::vec(any::<u8>(), 0..300),
        arb_near(),
    ]) {
        let _ = BootcStatus::parse(&bytes);
    }
}

/// The four states of the drill's A to B to A walk.
#[test]
fn the_drills_states_parse() {
    let parse = |text: &str| BootcStatus::parse(text.as_bytes()).expect("a status");
    let installed = parse(include_str!("fixtures/installed.json"));
    let staged = parse(include_str!("fixtures/staged.json"));
    let queued = parse(include_str!("fixtures/rollback-queued.json"));
    let back = parse(include_str!("fixtures/rolled-back.json"));
    let (a, b) = (
        installed.booted.clone(),
        staged.staged.clone().expect("staged"),
    );
    assert_eq!((installed.staged, installed.rollback), (None, None));
    assert_eq!(staged.booted, a);
    assert_eq!((&queued.booted, queued.rollback.as_ref()), (&b, Some(&a)));
    assert!(queued.rollback_queued);
    assert_eq!((&back.booted, back.rollback.as_ref()), (&a, Some(&b)));
    assert!(!back.rollback_queued);
    assert_eq!(back.signature, Signature::ContainerPolicy);
}
