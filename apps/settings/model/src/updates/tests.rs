use super::*;
use proptest::prelude::*;

fn ready_snapshot() -> UpdatesSnapshot {
    UpdatesSnapshot {
        status: StatusKind::Staged {
            version: "26.12.1".to_owned(),
            digest: "sha256:9c4e18f".to_owned(),
            detail: "Verified 412 MB ostree delta staged in the background. Applies cleanly on your next restart.".to_owned(),
            highlights: vec![
                Highlight {
                    icon: "layers".to_owned(),
                    title: "Crisper typography & Warm Charcoal materials".to_owned(),
                    detail: "Harmonized 10pt Inter & JetBrains Mono scale.".to_owned(),
                    tag: "materials".to_owned(),
                },
                Highlight {
                    icon: "layout-grid".to_owned(),
                    title: "Workspace overview".to_owned(),
                    detail: "The pager, or a three-finger swipe, shows every workspace and window at once.".to_owned(),
                    tag: "desktop".to_owned(),
                },
            ],
        },
        last_checked: Some("Last checked today at 07:02".to_owned()),
        deployments: vec![
            DeploymentEntry {
                role: DeploymentRole::Next,
                version: "26.12.1".to_owned(),
                digest: "sha256:9c4e18f".to_owned(),
                summary: "Ready · applies on next restart".to_owned(),
                meta: "verified signature".to_owned(),
                can_rollback: false,
            },
            DeploymentEntry {
                role: DeploymentRole::Running,
                version: "26.11.3".to_owned(),
                digest: "sha256:8a4f2c1".to_owned(),
                summary: "Running now · installed 21 November".to_owned(),
                meta: "Fedora 42 base".to_owned(),
                can_rollback: false,
            },
            DeploymentEntry {
                role: DeploymentRole::Previous,
                version: "26.10.2".to_owned(),
                digest: "sha256:3e91b04".to_owned(),
                summary: "Kept fallback so you can return if needed".to_owned(),
                meta: "pinned".to_owned(),
                can_rollback: true,
            },
        ],
        layers: LayerStatus {
            flatpak: LayerSummary {
                status: "14 apps, all up to date".to_owned(),
            },
            vscode: LayerSummary {
                status: "Up to date".to_owned(),
            },
            firmware: FirmwareSummary {
                pending_count: 1,
                status: "System Firmware 1.14 waiting · requires AC power".to_owned(),
                device: Some("System Firmware 1.14".to_owned()),
            },
        },
    }
}

#[test]
fn staged_state_shows_accent_hero_highlights_deployments_and_layers() {
    let mut state = UpdatesState::default();
    assert_eq!(
        step(
            &mut state,
            UpdatesEvent::Snapshot(Box::new(ready_snapshot()))
        ),
        None
    );
    assert_eq!(state.waiting_count(), 1);

    let v = view(&state).unwrap();
    assert!(v.hero.accent_top);
    assert!(v.hero.brand_mark);
    assert_eq!(v.hero.title.as_str(), "Alder 26.12.1 is ready");
    assert_eq!(
        v.hero.note.as_ref().map(|n| n.as_str()),
        Some("Applies on next restart")
    );
    assert_eq!(
        v.hero.primary_action.as_ref().map(|a| a.text.as_str()),
        Some("Restart now")
    );
    assert!(v.hero.secondary_action.is_none());
    assert_eq!(v.highlights.len(), 2);
    assert_eq!(v.highlights[0].tag.as_str(), "materials");
    assert_eq!(v.highlights[1].tag.as_str(), "desktop");
    // App updates live in Bazaar; groves are not mentioned on the main page (#1365).
    assert!(v.layers[0].detail.as_str().contains("Bazaar"));
    for highlight in &v.highlights {
        assert!(!highlight.title.as_str().to_lowercase().contains("grove"));
        assert!(!highlight.detail.as_str().to_lowercase().contains("grove"));
    }
    for layer in &v.layers {
        assert!(!layer.title.as_str().to_lowercase().contains("grove"));
        assert!(!layer.detail.as_str().to_lowercase().contains("grove"));
    }
    assert_eq!(v.deployments.len(), 3);
    assert!(v.deployments_empty_note.is_none());
    assert!(matches!(v.deployments[0].badge, DeploymentBadge::Next(_)));
    assert!(matches!(
        v.deployments[1].badge,
        DeploymentBadge::Running(_)
    ));
    assert!(matches!(
        v.deployments[2].badge,
        DeploymentBadge::Rollback(_)
    ));
    assert_eq!(v.layers.len(), 3);
    assert!(matches!(v.layers[0].end, LayerRowEnd::Quiet(_)));
    assert!(matches!(v.layers[1].end, LayerRowEnd::Quiet(_)));
    assert!(matches!(v.layers[2].end, LayerRowEnd::Action(_)));

    assert_eq!(
        step(&mut state, UpdatesEvent::RestartAndUpdate),
        Some(UpdatesCommand::Restart)
    );
}

#[test]
fn rollback_requires_confirmation_and_explains_what_stays_intact() {
    let mut state = UpdatesState::default();
    step(
        &mut state,
        UpdatesEvent::Snapshot(Box::new(ready_snapshot())),
    );

    // Requesting rollback opens a dialog naming BOTH versions and explaining what is/is not undone.
    assert_eq!(step(&mut state, UpdatesEvent::RequestRollback), None);
    let v = view(&state).unwrap();
    let confirm = v.confirm.expect("rollback confirmation dialog");
    assert_eq!(
        confirm.title().as_str(),
        "Roll back from Alder 26.11.3 to Alder 26.10.2?"
    );
    let body = confirm.body().as_str();
    assert!(body.contains("26.11.3"), "{body}");
    assert!(body.contains("26.10.2"), "{body}");
    assert!(body.contains("/etc"), "{body}");
    assert!(body.contains("system"), "{body}");
    assert!(body.contains("home"), "{body}");
    assert!(body.contains("apps"), "{body}");
    assert!(body.contains("groves"), "{body}");
    assert_eq!(confirm.confirm().emphasis, Emphasis::Danger);

    // Cancelling closes the dialog with no command.
    assert_eq!(step(&mut state, UpdatesEvent::CancelDialog), None);
    assert!(view(&state).unwrap().confirm.is_none());

    // Confirming after closing does nothing.
    assert_eq!(step(&mut state, UpdatesEvent::ConfirmRollback), None);

    // Re-opening and confirming emits Rollback.
    assert_eq!(step(&mut state, UpdatesEvent::RequestRollback), None);
    assert_eq!(
        step(&mut state, UpdatesEvent::ConfirmRollback),
        Some(UpdatesCommand::Rollback)
    );
    assert!(view(&state).unwrap().confirm.is_none());

    // Once queued, hero shows rollback as waiting with Restart now and Cancel, and previous row shows Waiting.
    assert_eq!(step(&mut state, UpdatesEvent::RollbackQueued), None);
    let v = view(&state).unwrap();
    assert!(v.hero.accent_top);
    assert!(v.hero.title.as_str().contains("26.10.2"));
    assert!(v.hero.title.as_str().contains("waiting"));
    assert_eq!(
        v.hero.primary_action.as_ref().map(|a| a.text.as_str()),
        Some("Restart now")
    );
    assert_eq!(
        v.hero.secondary_action.as_ref().map(|a| a.text.as_str()),
        Some("Cancel")
    );
    assert!(v.deployments.iter().any(|d| matches!(
        &d.badge,
        DeploymentBadge::Next(label) if label.as_str() == "Waiting"
    )));

    // Cancelling the waiting rollback emits CancelRollback and restores Roll back… on completion.
    assert_eq!(
        step(&mut state, UpdatesEvent::CancelRollback),
        Some(UpdatesCommand::CancelRollback)
    );
    assert_eq!(
        step(&mut state, UpdatesEvent::RollbackCancelled(None)),
        None
    );
    let v = view(&state).unwrap();
    assert!(v.hero.secondary_action.is_none());
    assert!(
        v.deployments
            .iter()
            .any(|d| matches!(&d.badge, DeploymentBadge::Rollback(_)))
    );
}

#[test]
fn fake_updates_port_drives_staged_rollback_cancel_and_reboot() {
    let mut port = FakeUpdatesPort::new(BootcInfo {
        booted: BootcDeployment {
            digest: "sha256:8a4f2c1000000000000000000000000000000000000000000000000000000002"
                .to_owned(),
            version: Some("26.11.3".to_owned()),
            timestamp: None,
            pinned: false,
        },
        staged: Some(BootcDeployment {
            digest: "sha256:9c4e18f000000000000000000000000000000000000000000000000000000001"
                .to_owned(),
            version: Some("26.12.1".to_owned()),
            timestamp: None,
            pinned: false,
        }),
        rollback: Some(BootcDeployment {
            digest: "sha256:3e91b04000000000000000000000000000000000000000000000000000000003"
                .to_owned(),
            version: Some("26.10.2".to_owned()),
            timestamp: None,
            pinned: true,
        }),
        rollback_queued: false,
        signature_verified: true,
        origin_image: Some("ghcr.io/alderlinux/alder:stable".to_owned()),
        daemon_state: None,
        last_detail: None,
    });

    // Read staged/running/previous from fake port.
    let info = port.status().unwrap();
    let snap = snapshot_from_bootc(&info, None, LayerStatus::default());
    let mut state = UpdatesState::default();
    step(&mut state, UpdatesEvent::Snapshot(Box::new(snap)));
    let v = view(&state).unwrap();
    assert_eq!(v.deployments.len(), 3);
    assert_eq!(v.deployments[0].version.as_str(), "26.12.1");
    assert_eq!(v.deployments[1].version.as_str(), "26.11.3");
    assert_eq!(v.deployments[2].version.as_str(), "26.10.2");

    // Request -> confirm -> rollback through port -> cancel through port -> rollback again -> reboot.
    step(&mut state, UpdatesEvent::RequestRollback);
    assert_eq!(
        step(&mut state, UpdatesEvent::ConfirmRollback),
        Some(UpdatesCommand::Rollback)
    );
    let after_rb = port.rollback().unwrap();
    assert!(after_rb.rollback_queued);
    step(
        &mut state,
        UpdatesEvent::Snapshot(Box::new(snapshot_from_bootc(
            &after_rb,
            None,
            LayerStatus::default(),
        ))),
    );
    assert!(matches!(
        view(&state)
            .unwrap()
            .hero
            .secondary_action
            .as_ref()
            .map(|a| a.text.as_str()),
        Some("Cancel")
    ));

    // Cancel rollback through fake port.
    assert_eq!(
        step(&mut state, UpdatesEvent::CancelRollback),
        Some(UpdatesCommand::CancelRollback)
    );
    let after_cancel = port.cancel_rollback().unwrap();
    assert!(!after_cancel.rollback_queued);
    step(
        &mut state,
        UpdatesEvent::RollbackCancelled(Some(Box::new(snapshot_from_bootc(
            &after_cancel,
            None,
            LayerStatus::default(),
        )))),
    );
    assert!(view(&state).unwrap().hero.secondary_action.is_none());

    // Queue rollback again and reboot into 26.10.2.
    let _ = port.rollback().unwrap();
    port.reboot();
    let booted_after = port.status().unwrap();
    assert_eq!(booted_after.booted.version.as_deref(), Some("26.10.2"));
    assert!(booted_after.staged.is_none());
    assert!(!booted_after.rollback_queued);
    assert_eq!(
        port.calls,
        [
            "status",
            "rollback",
            "cancel_rollback",
            "rollback",
            "status"
        ]
    );
}

#[test]
fn parses_alder_updated_dbus_status_summary_json() {
    let json = r#"{
        "state": "ready",
        "booted": { "digest": "sha256:8a4f2c1000000000", "version": "26.11.3" },
        "staged": { "digest": "sha256:9c4e18f000000000", "version": "26.12.1" },
        "rollback": { "digest": "sha256:3e91b04000000000", "version": "26.10.2" },
        "rollback_queued": false,
        "policy_enforced": true,
        "ready_for_reboot": true,
        "origin": { "image": "ghcr.io/alderlinux/alder:stable", "transport": "registry" }
    }"#;
    let info = parse_updated_status(json).unwrap();
    assert_eq!(info.booted.version.as_deref(), Some("26.11.3"));
    assert_eq!(
        info.staged.as_ref().and_then(|s| s.version.as_deref()),
        Some("26.12.1")
    );
    assert_eq!(
        info.rollback.as_ref().and_then(|r| r.version.as_deref()),
        Some("26.10.2")
    );
    assert!(info.signature_verified);
    assert!(!info.rollback_queued);
}

#[test]
fn u9_firmware_never_auto_flashed_without_explicit_confirmation() {
    let mut state = UpdatesState::default();
    // Receiving a snapshot with pending firmware never flashes.
    assert_eq!(
        step(
            &mut state,
            UpdatesEvent::Snapshot(Box::new(ready_snapshot()))
        ),
        None
    );
    // Checking for updates never flashes.
    assert_eq!(
        step(&mut state, UpdatesEvent::CheckNow),
        Some(UpdatesCommand::CheckNow)
    );
    // Confirming without requesting first never flashes.
    assert_eq!(step(&mut state, UpdatesEvent::ConfirmFirmwareUpdate), None);
    // Requesting opens the confirmation dialog and does not flash yet.
    assert_eq!(step(&mut state, UpdatesEvent::RequestFirmwareUpdate), None);
    let confirm = view(&state).unwrap().confirm.expect("firmware dialog");
    assert!(confirm.body().as_str().contains("AC power"));
    // Cancelling does not flash.
    assert_eq!(step(&mut state, UpdatesEvent::CancelDialog), None);
    assert_eq!(step(&mut state, UpdatesEvent::ConfirmFirmwareUpdate), None);
    // Explicit request + confirmation emits UpdateFirmware.
    assert_eq!(step(&mut state, UpdatesEvent::RequestFirmwareUpdate), None);
    assert_eq!(
        step(&mut state, UpdatesEvent::ConfirmFirmwareUpdate),
        Some(UpdatesCommand::UpdateFirmware)
    );
    // Result clears pending firmware count.
    assert_eq!(
        step(
            &mut state,
            UpdatesEvent::FirmwareUpdated(Ok("All device firmware is up to date".to_owned()))
        ),
        None
    );
    let v = view(&state).unwrap();
    assert!(matches!(v.layers[2].end, LayerRowEnd::Quiet(_)));
}

#[test]
fn up_to_date_checking_and_error_states_render_cleanly() {
    let mut state = UpdatesState::default();
    // Default (no snapshot yet) is Checking.
    let v = view(&state).unwrap();
    assert!(!v.hero.accent_top);
    assert!(v.hero.title.as_str().contains("Checking"));

    // Up-to-date state has no badge count and no primary restart button.
    let up_to_date = UpdatesSnapshot {
        status: StatusKind::UpToDate {
            version: "26.12.1".to_owned(),
            detail: "Checked automatically in the background.".to_owned(),
        },
        last_checked: Some("Last checked today at 07:02".to_owned()),
        deployments: vec![DeploymentEntry {
            role: DeploymentRole::Running,
            version: "26.12.1".to_owned(),
            digest: "sha256:9c4e18f".to_owned(),
            summary: "Running now".to_owned(),
            meta: "Fedora 42 base".to_owned(),
            can_rollback: false,
        }],
        layers: LayerStatus::default(),
    };
    step(&mut state, UpdatesEvent::Snapshot(Box::new(up_to_date)));
    assert_eq!(state.waiting_count(), 0);
    let v = view(&state).unwrap();
    assert!(!v.hero.accent_top);
    assert_eq!(v.hero.tone, Tone::Ok);
    assert!(v.hero.primary_action.is_none());
    assert_eq!(step(&mut state, UpdatesEvent::RestartAndUpdate), None);

    // Error state shows failure, Try again button, and plain fallback row when deployments empty.
    step(
        &mut state,
        UpdatesEvent::CheckFailed("Could not reach registry".to_owned()),
    );
    let v = view(&state).unwrap();
    assert_eq!(v.hero.tone, Tone::Danger);
    assert_eq!(v.hero.title.as_str(), "Could not check for updates");
    assert_eq!(
        v.hero.primary_action.as_ref().map(|a| a.text.as_str()),
        Some("Try again")
    );

    let mut err_only = UpdatesState::default();
    step(
        &mut err_only,
        UpdatesEvent::CheckFailed("Service unavailable".to_owned()),
    );
    assert!(view(&err_only).unwrap().deployments_empty_note.is_some());
}

#[test]
fn preferences_emit_save_only_on_change_and_round_trip() {
    let mut state = UpdatesState::default();
    // Same value is a no-op.
    assert_eq!(
        step(&mut state, UpdatesEvent::SetChannel(Channel::Stable)),
        None
    );
    // Changing emits SavePreferences.
    let cmd = step(&mut state, UpdatesEvent::SetChannel(Channel::Testing));
    assert_eq!(
        cmd,
        Some(UpdatesCommand::SavePreferences(Preferences {
            channel: Channel::Testing,
            policy: UpdatePolicy::Automatic,
            pause_on_metered: true,
        }))
    );
    let cmd = step(&mut state, UpdatesEvent::SetPolicy(UpdatePolicy::Notify));
    assert_eq!(
        cmd,
        Some(UpdatesCommand::SavePreferences(Preferences {
            channel: Channel::Testing,
            policy: UpdatePolicy::Notify,
            pause_on_metered: true,
        }))
    );
    let cmd = step(&mut state, UpdatesEvent::SetPauseOnMetered(false));
    assert_eq!(
        cmd,
        Some(UpdatesCommand::SavePreferences(Preferences {
            channel: Channel::Testing,
            policy: UpdatePolicy::Notify,
            pause_on_metered: false,
        }))
    );
    let formatted = format_preferences(&state.preferences());
    assert_eq!(parse_preferences(&formatted), state.preferences());
}

#[test]
fn parses_bootc_status_json_with_staged_booted_and_rollback() {
    let json = r#"{
        "apiVersion": "org.containers.bootc/v1",
        "kind": "BootcHost",
        "spec": {
            "image": {
                "image": "ghcr.io/alderlinux/alder:stable",
                "transport": "registry",
                "signature": "containerPolicy"
            }
        },
        "status": {
            "staged": {
                "image": {
                    "imageDigest": "sha256:9c4e18f000000000000000000000000000000000000000000000000000000001",
                    "version": "26.12.1"
                },
                "downloadOnly": false
            },
            "booted": {
                "image": {
                    "imageDigest": "sha256:8a4f2c1000000000000000000000000000000000000000000000000000000002",
                    "version": "26.11.3",
                    "timestamp": "2026-11-21T09:15:00Z"
                }
            },
            "rollback": {
                "image": {
                    "imageDigest": "sha256:3e91b04000000000000000000000000000000000000000000000000000000003",
                    "version": "26.10.2"
                },
                "pinned": true
            },
            "rollbackQueued": false
        }
    }"#;
    let info = parse_bootc_status(json).unwrap();
    assert!(info.signature_verified);
    assert_eq!(info.booted.version.as_deref(), Some("26.11.3"));
    assert_eq!(
        info.staged.as_ref().and_then(|s| s.version.as_deref()),
        Some("26.12.1")
    );
    assert!(info.rollback.as_ref().is_some_and(|r| r.pinned));

    let snap = snapshot_from_bootc(
        &info,
        Some("Last checked just now".into()),
        LayerStatus::default(),
    );
    assert!(matches!(snap.status, StatusKind::Staged { .. }));
    assert_eq!(snap.deployments.len(), 3);
    assert_eq!(snap.deployments[0].digest, "sha256:9c4e18f");
    assert_eq!(snap.deployments[2].meta, "pinned");
    assert!(snap.deployments[2].can_rollback);
}

#[test]
fn download_only_staged_deployment_is_not_shown_as_next() {
    let json = r#"{
        "apiVersion": "org.containers.bootc/v1",
        "kind": "BootcHost",
        "status": {
            "staged": {
                "image": { "imageDigest": "sha256:aaaaaaa", "version": "26.12.2" },
                "downloadOnly": true
            },
            "booted": {
                "image": { "imageDigest": "sha256:bbbbbbb", "version": "26.12.1" }
            }
        }
    }"#;
    let info = parse_bootc_status(json).unwrap();
    assert!(info.staged.is_none());
    let snap = snapshot_from_bootc(&info, None, LayerStatus::default());
    assert!(matches!(snap.status, StatusKind::UpToDate { .. }));
}

#[test]
fn parses_fwupd_json_for_pending_and_empty_updates() {
    let pending = r#"{
        "Devices": [
            { "Name": "System Firmware", "Releases": [ { "Version": "1.14" } ] }
        ]
    }"#;
    let fw = parse_fwupd_updates(pending).unwrap();
    assert_eq!(fw.pending_count, 1);
    assert_eq!(fw.device.as_deref(), Some("System Firmware 1.14"));
    assert!(fw.status.contains("AC power"));

    let empty = r#"{ "Devices": [ { "Name": "SSD", "Releases": [] } ] }"#;
    let fw = parse_fwupd_updates(empty).unwrap();
    assert_eq!(fw.pending_count, 0);
}

#[test]
fn updated_status_surfaces_skip_and_failure_details() {
    let metered = r#"{
        "state": "idle",
        "booted": { "digest": "sha256:bbbbbbb", "version": "26.12.1" },
        "rollback_queued": false,
        "policy_enforced": true,
        "detail": "the connection is metered"
    }"#;
    let info = parse_updated_status(metered).unwrap();
    let snap = snapshot_from_bootc(&info, None, LayerStatus::default());
    match snap.status {
        StatusKind::UpToDate { detail, .. } => {
            assert!(detail.contains("the connection is metered"), "{detail}");
        }
        other => panic!("expected UpToDate with pause detail, got {other:?}"),
    }

    let failed = r#"{
        "state": "failed",
        "booted": { "digest": "sha256:bbbbbbb", "version": "26.12.1" },
        "rollback": { "digest": "sha256:aaaaaaa", "version": "26.12.0" },
        "rollback_queued": false,
        "policy_enforced": true,
        "detail": "A signature was required, but no signature exists"
    }"#;
    let info = parse_updated_status(failed).unwrap();
    let snap = snapshot_from_bootc(&info, None, LayerStatus::default());
    assert_eq!(snap.deployments.len(), 2);
    match snap.status {
        StatusKind::Error { message } => {
            assert!(message.contains("A signature was required"), "{message}");
        }
        other => panic!("expected Error with failure detail, got {other:?}"),
    }
}

proptest! {
    #[test]
    fn parsers_are_total_over_arbitrary_text(text in ".{0,300}") {
        let _ = parse_bootc_status(&text);
        let _ = parse_updated_status(&text);
        let _ = parse_fwupd_updates(&text);
        let _ = parse_preferences(&text);
        let _ = short_digest(&text);
    }
}
