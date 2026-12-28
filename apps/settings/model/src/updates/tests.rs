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
                    icon: "box".to_owned(),
                    title: "Live grove telemetry & taskbar ambient indicator".to_owned(),
                    detail: "See active grove context quietly beside the workspace pager.".to_owned(),
                    tag: "groves".to_owned(),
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
        Some("Restart and update")
    );
    assert_eq!(v.highlights.len(), 2);
    assert_eq!(v.highlights[0].tag.as_str(), "materials");
    assert_eq!(v.highlights[1].tag.as_str(), "groves");
    assert_eq!(v.deployments.len(), 3);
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

    // Requesting rollback opens a dialog and emits no command.
    assert_eq!(step(&mut state, UpdatesEvent::RequestRollback), None);
    let v = view(&state).unwrap();
    let confirm = v.confirm.expect("rollback confirmation dialog");
    assert_eq!(confirm.title().as_str(), "Roll back to Alder 26.10.2?");
    let body = confirm.body().as_str();
    assert!(body.contains("/usr"), "{body}");
    assert!(body.contains("/etc"), "{body}");
    assert!(body.contains("/home"), "{body}");
    assert!(body.contains("Flatpak"), "{body}");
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

    // Once queued, hero switches to rollback queued and previous row is no longer actionable.
    assert_eq!(step(&mut state, UpdatesEvent::RollbackQueued), None);
    let v = view(&state).unwrap();
    assert!(v.hero.accent_top);
    assert!(v.hero.title.as_str().contains("26.10.2"));
    assert!(matches!(v.deployments[2].badge, DeploymentBadge::Quiet(_)));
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

    // Error state shows failure and Try again button.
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

proptest! {
    #[test]
    fn parsers_are_total_over_arbitrary_text(text in ".{0,300}") {
        let _ = parse_bootc_status(&text);
        let _ = parse_fwupd_updates(&text);
        let _ = parse_preferences(&text);
        let _ = short_digest(&text);
    }
}
