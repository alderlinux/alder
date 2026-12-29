//! End-to-end integration tests for `alder-updated` (daemon + session notifier) over fakes and
//! real on-disk record/notice persistence.

use std::io;

use alder_domain::ImageDigest;
use alder_update_core::{Conditions, Loaded};
use alder_updated::bootc::{BootcDeployments, CommandOutput, CommandRunner};
use alder_updated::conditions::FixedConditions;
use alder_updated::dbus::XML;
use alder_updated::notify::{
    FileNoticeStore, NotificationBackend, SessionNotifier, SettingsOpener,
};
use alder_updated::polkit::{Caller, FakeAuthority};
use alder_updated::record_tree::open_record_file;
use alder_updated::service::{ServiceBackend, ServiceError, StatusSummary, UpdateService};
use alder_updated::{INTERFACE, POLKIT_ACTION_MANAGE};
use serde_json::json;

fn digest(n: u8) -> ImageDigest {
    ImageDigest::parse(&format!("sha256:{}", format!("{n:02x}").repeat(32))).expect("digest")
}

fn caller(name: &str) -> Caller {
    Caller {
        bus_name: name.to_owned(),
        uid: Some(1000),
    }
}

#[derive(Clone, Debug)]
struct FakeBootcState {
    booted: ImageDigest,
    booted_version: String,
    staged: Option<(ImageDigest, String, bool)>, // (digest, version, download_only)
    rollback: Option<(ImageDigest, String)>,
    rollback_queued: bool,
    signature: String,
    registry_newest: ImageDigest,
    registry_version: String,
    fail_download_signature: bool,
    invocations: Vec<(String, Vec<String>)>,
}

impl FakeBootcState {
    fn new(booted: ImageDigest, newest: ImageDigest) -> Self {
        Self {
            booted,
            booted_version: "26.12.0".to_owned(),
            staged: None,
            rollback: None,
            rollback_queued: false,
            signature: "containerPolicy".to_owned(),
            registry_newest: newest,
            registry_version: "26.12.1".to_owned(),
            fail_download_signature: false,
            invocations: Vec::new(),
        }
    }

    fn status_json(&self) -> Vec<u8> {
        let entry = |d: &ImageDigest, ver: &str, download_only: bool| {
            json!({
                "image": {
                    "image": {
                        "image": "ghcr.io/alderlinux/alder:testing",
                        "transport": "registry"
                    },
                    "imageDigest": d.as_str(),
                    "architecture": "amd64",
                    "version": ver
                },
                "downloadOnly": download_only,
                "incompatible": false,
                "pinned": false
            })
        };
        let staged = self
            .staged
            .as_ref()
            .map(|(d, v, dl)| entry(d, v, *dl))
            .unwrap_or(serde_json::Value::Null);
        let rollback = self
            .rollback
            .as_ref()
            .map(|(d, v)| entry(d, v, false))
            .unwrap_or(serde_json::Value::Null);

        json!({
            "apiVersion": "org.containers.bootc/v1",
            "kind": "BootcHost",
            "metadata": {"name": "host"},
            "spec": {
                "image": {
                    "image": "ghcr.io/alderlinux/alder:testing",
                    "transport": "registry",
                    "signature": self.signature
                }
            },
            "status": {
                "booted": entry(&self.booted, &self.booted_version, false),
                "staged": staged,
                "rollback": rollback,
                "rollbackQueued": self.rollback_queued
            }
        })
        .to_string()
        .into_bytes()
    }

    fn reboot(&mut self) {
        if self.rollback_queued {
            if let Some((prev, prev_ver)) = self.rollback.take() {
                let old = std::mem::replace(&mut self.booted, prev);
                let old_ver = std::mem::replace(&mut self.booted_version, prev_ver);
                self.rollback = Some((old, old_ver));
            }
            self.staged = None;
            self.rollback_queued = false;
        } else if let Some((next, next_ver, false)) = self.staged.take() {
            let old = std::mem::replace(&mut self.booted, next);
            let old_ver = std::mem::replace(&mut self.booted_version, next_ver);
            self.rollback = Some((old, old_ver));
            self.rollback_queued = false;
        } else {
            self.staged = None;
        }
    }
}

impl CommandRunner for FakeBootcState {
    fn run(&mut self, program: &str, args: &[&str]) -> io::Result<CommandOutput> {
        self.invocations.push((
            program.to_owned(),
            args.iter().map(|a| (*a).to_owned()).collect(),
        ));
        match (program, args) {
            ("bootc", ["status", "--format=json"]) => Ok(CommandOutput {
                code: 0,
                stdout: self.status_json(),
                stderr: Vec::new(),
            }),
            ("skopeo", ["inspect", "--no-tags", "--format", "{{.Digest}}", _]) => {
                Ok(CommandOutput {
                    code: 0,
                    stdout: format!("{}\n", self.registry_newest.as_str()).into_bytes(),
                    stderr: Vec::new(),
                })
            }
            ("bootc", ["upgrade", "--download-only", "--quiet"]) => {
                if self.fail_download_signature {
                    return Ok(CommandOutput {
                        code: 1,
                        stdout: Vec::new(),
                        stderr: b"error: Pulling image: A signature was required, but no signature exists".to_vec(),
                    });
                }
                self.staged = Some((
                    self.registry_newest.clone(),
                    self.registry_version.clone(),
                    true,
                ));
                Ok(CommandOutput {
                    code: 0,
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                })
            }
            ("bootc", ["upgrade", "--quiet"]) => {
                if self.fail_download_signature {
                    return Ok(CommandOutput {
                        code: 1,
                        stdout: Vec::new(),
                        stderr: b"error: image signature verification failed".to_vec(),
                    });
                }
                self.staged = Some((
                    self.registry_newest.clone(),
                    self.registry_version.clone(),
                    false,
                ));
                self.rollback_queued = false;
                Ok(CommandOutput {
                    code: 0,
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                })
            }
            ("bootc", ["rollback"]) => {
                if self.rollback.is_none() {
                    return Ok(CommandOutput {
                        code: 1,
                        stdout: Vec::new(),
                        stderr: b"error: no rollback deployment".to_vec(),
                    });
                }
                self.rollback_queued = !self.rollback_queued;
                self.staged = None;
                Ok(CommandOutput {
                    code: 0,
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                })
            }
            _ => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("unexpected command: {program} {args:?}"),
            )),
        }
    }
}

#[derive(Default)]
struct FakeNotifications {
    next_id: u32,
    sent: Vec<(u32, u32, String, String)>, // (assigned_id, replaces_id, summary, body)
    closed: Vec<u32>,
}

impl NotificationBackend for FakeNotifications {
    fn send_ready(&mut self, replaces_id: u32, summary: &str, body: &str) -> Result<u32, String> {
        self.next_id = self.next_id.saturating_add(1);
        let id = self.next_id;
        self.sent
            .push((id, replaces_id, summary.to_owned(), body.to_owned()));
        Ok(id)
    }

    fn close(&mut self, id: u32) -> Result<(), String> {
        self.closed.push(id);
        Ok(())
    }
}

#[derive(Default)]
struct FakeSettingsOpener {
    opened_count: usize,
}

impl SettingsOpener for FakeSettingsOpener {
    fn open_updates_page(&mut self) -> Result<(), String> {
        self.opened_count = self.opened_count.saturating_add(1);
        Ok(())
    }
}

#[test]
fn stage_notify_click_reboot_and_clear_stale_notice() {
    let dir = tempfile::tempdir().expect("tempdir");
    let record_path = dir.path().join("var/lib/alder-update/record.json");
    let notice_path = dir.path().join("state/update-notice.json");

    let bootc = FakeBootcState::new(digest(1), digest(2));
    let file = open_record_file(&record_path).expect("record file");
    let (mut svc, loaded) = UpdateService::start(
        BootcDeployments::new(bootc),
        file,
        FixedConditions(Conditions::default()),
        FakeAuthority::allow_all(),
    )
    .expect("start");
    assert_eq!(loaded, Loaded::Absent);

    let mut notifier = SessionNotifier::new(
        FakeNotifications::default(),
        FakeSettingsOpener::default(),
        FileNoticeStore::new(notice_path.clone()),
    );

    // Initial status: booted on 1, nothing staged.
    let (initial, _) = svc.status().expect("status");
    assert!(!initial.ready_for_reboot);
    notifier.handle_status(&initial);
    assert!(notifier.notifications().sent.is_empty());

    // CheckNow stages digest(2) and marks it ready for reboot.
    let (staged, changed) = svc.check_now(&caller(":1.10")).expect("check_now");
    assert!(changed);
    assert!(staged.ready_for_reboot);
    assert_eq!(
        staged.staged.as_ref().map(|d| d.digest.as_str()),
        Some(digest(2).as_str())
    );
    assert_eq!(
        svc.driver().ports().announced(),
        &[digest(2)],
        "driver should announce staged digest once"
    );

    // JSON round-trip over D-Bus Changed signal into SessionNotifier.
    let wire_json = staged.to_json().expect("json");
    let decoded = StatusSummary::from_json(&wire_json).expect("decode");
    notifier.handle_status(&decoded);
    assert_eq!(notifier.notifications().sent.len(), 1);
    let (id, replaces, title, body) = &notifier.notifications().sent[0];
    assert_eq!(*id, 1);
    assert_eq!(*replaces, 0);
    assert_eq!(title, "Alder 26.12.1 is ready");
    assert_eq!(body, "Applies the next time you restart.");

    // Clicking the notification opens Settings -> System Updates.
    notifier.handle_action_invoked(*id, "default");
    assert_eq!(notifier.opener().opened_count, 1);

    // Duplicate Changed signal does not raise a second notification (U5).
    notifier.handle_status(&decoded);
    assert_eq!(notifier.notifications().sent.len(), 1);

    // Verify U9/U10: never invoked fwupdmgr or groves.
    for (prog, _) in &svc.driver().ports().runner().invocations {
        assert!(
            prog == "bootc" || prog == "skopeo",
            "unexpected external program invoked: {prog}"
        );
    }

    // Simulate machine reboot into digest(2) + fresh daemon + fresh session notifier.
    let (ports, _old_file, conds, auth) = svc.into_parts();
    let mut runner = ports.runner().clone();
    runner.reboot();
    let new_file = open_record_file(&record_path).expect("reopen record");
    let (mut svc_after, loaded_after) =
        UpdateService::start(BootcDeployments::new(runner), new_file, conds, auth)
            .expect("restart");
    assert_eq!(loaded_after, Loaded::Read);

    let mut notifier_after = SessionNotifier::new(
        FakeNotifications::default(),
        FakeSettingsOpener::default(),
        FileNoticeStore::new(notice_path),
    );
    let (after_boot, _) = svc_after.status().expect("status after boot");
    assert_eq!(
        after_boot.booted.as_ref().map(|d| d.digest.as_str()),
        Some(digest(2).as_str())
    );
    assert!(!after_boot.ready_for_reboot);

    // Claim U8 (#1430): reconciling after reboot immediately closes the stale notice id=1 and
    // never raises a notification for digest(2) again!
    notifier_after.handle_status(&after_boot);
    assert_eq!(notifier_after.notifications().closed, vec![1]);
    assert!(notifier_after.notifications().sent.is_empty());
    assert_eq!(notifier_after.state().active(), None);

    // Subsequent CheckNow after reboot never re-notifies for digest(2).
    let (again, _) = svc_after.check_now(&caller(":1.11")).expect("check again");
    notifier_after.handle_status(&again);
    assert!(notifier_after.notifications().sent.is_empty());
}

#[test]
fn rollback_queues_previous_image_clears_notice_and_blocks_restaging_u4() {
    let dir = tempfile::tempdir().expect("tempdir");
    let record_path = dir.path().join("record.json");
    let notice_path = dir.path().join("notice.json");

    // Start already booted on digest(2) with rollback digest(1), and digest(3) published.
    let mut bootc = FakeBootcState::new(digest(2), digest(3));
    bootc.rollback = Some((digest(1), "26.12.0".to_owned()));
    bootc.booted_version = "26.12.1".to_owned();
    bootc.registry_version = "26.12.2".to_owned();

    let file = open_record_file(&record_path).expect("record");
    let (mut svc, _) = UpdateService::start(
        BootcDeployments::new(bootc),
        file,
        FixedConditions(Conditions::default()),
        FakeAuthority::allow_all(),
    )
    .expect("start");

    let mut notifier = SessionNotifier::new(
        FakeNotifications::default(),
        FakeSettingsOpener::default(),
        FileNoticeStore::new(notice_path),
    );

    // Stage digest(3) so a notification is active.
    let (staged, _) = svc.stage(&caller(":1.20")).expect("stage");
    notifier.handle_status(&staged);
    assert_eq!(notifier.notifications().sent.len(), 1);
    let active_id = notifier.notifications().sent[0].0;

    // Now request Rollback: clears the staged update and queues rollback to digest(1).
    let (rb, changed) = svc.rollback(&caller(":1.20")).expect("rollback");
    assert!(changed);
    assert!(rb.rollback_queued);
    assert!(!rb.ready_for_reboot);
    notifier.handle_status(&rb);
    assert_eq!(notifier.notifications().closed, vec![active_id]);
    assert_eq!(notifier.state().active(), None);

    // Reboot into digest(1) with registry offering digest(2) (the one we just rolled back from).
    let (ports, _f, conds, auth) = svc.into_parts();
    let mut runner = ports.runner().clone();
    runner.reboot();
    runner.registry_newest = digest(2);
    runner.invocations.clear();

    let (mut svc_after, _) = UpdateService::start(
        BootcDeployments::new(runner),
        open_record_file(&record_path).expect("reopen"),
        conds,
        auth,
    )
    .expect("restart");

    let (after_rb, _) = svc_after.check_now(&caller(":1.21")).expect("check_now");
    assert_eq!(
        after_rb.booted.as_ref().map(|d| d.digest.as_str()),
        Some(digest(1).as_str())
    );
    assert_eq!(
        after_rb.staged, None,
        "U4: rolled-back digest must not be re-staged"
    );
    assert!(
        !svc_after
            .driver()
            .ports()
            .runner()
            .invocations
            .iter()
            .any(|(p, args)| p == "bootc" && args.first().map(String::as_str) == Some("upgrade")),
        "U4: bootc upgrade must not be called for rolled-back digest"
    );
}

#[test]
fn polkit_refusal_blocks_mutating_calls_but_allows_status() {
    let dir = tempfile::tempdir().expect("tempdir");
    let record_path = dir.path().join("record.json");

    let mut bootc = FakeBootcState::new(digest(1), digest(2));
    bootc.rollback = Some((digest(0), "26.11.0".to_owned()));

    let (mut svc, _) = UpdateService::start(
        BootcDeployments::new(bootc),
        open_record_file(&record_path).expect("record"),
        FixedConditions(Conditions::default()),
        FakeAuthority::deny_all(),
    )
    .expect("start");
    svc.driver_mut()
        .ports_mut()
        .runner_mut()
        .invocations
        .clear();

    // Unprivileged Status() always works.
    let (status, _) = svc.status().expect("status is unprivileged");
    assert_eq!(
        status.booted.as_ref().map(|d| d.digest.as_str()),
        Some(digest(1).as_str())
    );
    svc.driver_mut()
        .ports_mut()
        .runner_mut()
        .invocations
        .clear();

    // CheckNow, Stage, and Rollback are all Polkit-gated via dev.alderlinux.update.manage.
    assert_eq!(
        svc.check_now(&caller(":1.50")),
        Err(ServiceError::NotAuthorized)
    );
    assert_eq!(
        svc.stage(&caller(":1.50")),
        Err(ServiceError::NotAuthorized)
    );
    assert_eq!(
        svc.rollback(&caller(":1.50")),
        Err(ServiceError::NotAuthorized)
    );
    assert!(
        svc.driver().ports().runner().invocations.is_empty(),
        "no bootc/skopeo commands may run when Polkit refuses"
    );
    assert_eq!(svc.authority_mut().calls.len(), 3);
    assert!(
        svc.authority_mut()
            .calls
            .iter()
            .all(|(who, action)| who == ":1.50" && action == POLKIT_ACTION_MANAGE)
    );
}

#[test]
fn download_rules_prevent_downloads_when_offline_metered_or_low_battery() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cases = [
        Conditions {
            offline: true,
            metered: false,
            battery: None,
        },
        Conditions {
            offline: false,
            metered: true,
            battery: None,
        },
        Conditions {
            offline: false,
            metered: false,
            battery: Some(39),
        },
    ];
    for (idx, conds) in cases.into_iter().enumerate() {
        let record_path = dir.path().join(format!("record-{idx}.json"));
        let (mut svc, _) = UpdateService::start(
            BootcDeployments::new(FakeBootcState::new(digest(1), digest(2))),
            open_record_file(&record_path).expect("record"),
            FixedConditions(conds),
            FakeAuthority::allow_all(),
        )
        .expect("start");
        svc.driver_mut()
            .ports_mut()
            .runner_mut()
            .invocations
            .clear();

        // CheckNow skips quietly without downloading and surfaces the skip reason.
        let (summary, _) = svc.check_now(&caller(":1.60")).expect("check_now skips");
        assert_eq!(summary.staged, None);
        let expected_reason = if conds.offline {
            "there is no network connection"
        } else if conds.metered {
            "the connection is metered"
        } else {
            "battery charge is below 40%"
        };
        assert_eq!(summary.detail.as_deref(), Some(expected_reason));
        assert!(
            !svc.driver()
                .ports()
                .runner()
                .invocations
                .iter()
                .any(|(p, args)| p == "skopeo"
                    || (p == "bootc" && args.first().map(String::as_str) == Some("upgrade"))),
            "case {idx}: must not query registry or download"
        );

        // Stage explicitly refuses with ConditionsNotMet.
        assert!(matches!(
            svc.stage(&caller(":1.60")),
            Err(ServiceError::ConditionsNotMet(_))
        ));
    }
}

#[test]
fn unsigned_or_insecure_origin_is_refused_without_staging_or_notice() {
    let dir = tempfile::tempdir().expect("tempdir");

    // Case 1: insecure signature policy in bootc status.
    let mut insecure = FakeBootcState::new(digest(1), digest(2));
    insecure.signature = "insecure".to_owned();
    let (mut svc, _) = UpdateService::start(
        BootcDeployments::new(insecure),
        open_record_file(&dir.path().join("r1.json")).expect("record"),
        FixedConditions(Conditions::default()),
        FakeAuthority::allow_all(),
    )
    .expect("start");
    let (summary, _) = svc.check_now(&caller(":1.70")).expect("check_now");
    assert_eq!(summary.staged, None);
    assert!(!summary.ready_for_reboot);
    assert!(svc.driver().ports().announced().is_empty());

    // Case 2: containerPolicy enforced, but cosign signature fails on download.
    let mut bad_sig = FakeBootcState::new(digest(1), digest(2));
    bad_sig.fail_download_signature = true;
    let (mut svc2, _) = UpdateService::start(
        BootcDeployments::new(bad_sig),
        open_record_file(&dir.path().join("r2.json")).expect("record"),
        FixedConditions(Conditions::default()),
        FakeAuthority::allow_all(),
    )
    .expect("start");
    let (summary2, _) = svc2.check_now(&caller(":1.71")).expect("check_now");
    assert_eq!(summary2.staged, None);
    assert!(!summary2.ready_for_reboot);
    assert!(
        summary2
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("A signature was required, but no signature exists")),
        "expected bootc signature refusal detail, got {:?}",
        summary2.detail
    );
    assert!(svc2.driver().ports().announced().is_empty());

    // Once signed, a subsequent CheckNow stages cleanly and clears the refusal detail.
    svc2.driver_mut()
        .ports_mut()
        .runner_mut()
        .fail_download_signature = false;
    let (summary3, _) = svc2
        .check_now(&caller(":1.72"))
        .expect("check_now after signing");
    assert!(summary3.ready_for_reboot);
    assert_eq!(summary3.detail, None);
}

#[test]
fn u10_dbus_xml_declares_expected_interface_and_no_groves_dep() {
    let node = gio::DBusNodeInfo::for_xml(XML).expect("valid introspection XML");
    let iface = node.lookup_interface(INTERFACE).expect("Update1 interface");
    for method in ["Status", "CheckNow", "Stage", "Rollback", "CancelRollback"] {
        assert!(
            iface.lookup_method(method).is_some(),
            "missing D-Bus method {method}"
        );
    }
    assert!(
        iface.lookup_signal("Changed").is_some(),
        "missing D-Bus signal Changed"
    );

    // Claim U10: alder-updated must never depend on groves-client or any groves-* crate.
    let manifest = include_str!("../Cargo.toml");
    assert!(
        !manifest.contains("groves-"),
        "U10 violation: alder-updated Cargo.toml must not depend on groves-*"
    );
}

#[test]
fn rollback_and_cancel_rollback_toggle_cleanly_with_polkit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut bootc = FakeBootcState::new(digest(2), digest(2));
    bootc.rollback = Some((digest(1), "26.12.0".to_owned()));
    let (mut svc, _) = UpdateService::start(
        BootcDeployments::new(bootc),
        open_record_file(&dir.path().join("record.json")).expect("record"),
        FixedConditions(Conditions::default()),
        FakeAuthority::allow_all(),
    )
    .expect("start");

    let (rb, changed) = svc.rollback(&caller(":1.80")).expect("rollback");
    assert!(rb.rollback_queued);
    assert!(changed);

    let (cancelled, changed_back) = svc
        .cancel_rollback(&caller(":1.81"))
        .expect("cancel_rollback");
    assert!(!cancelled.rollback_queued);
    assert!(changed_back);

    // Second cancel is idempotent and succeeds cleanly.
    let (again, _) = svc
        .cancel_rollback(&caller(":1.82"))
        .expect("idempotent cancel_rollback");
    assert!(!again.rollback_queued);

    // Unauthorized caller is refused.
    svc.authority_mut().set_allow(false);
    let err = svc
        .cancel_rollback(&caller(":1.83"))
        .expect_err("polkit refusal");
    assert!(matches!(
        err,
        alder_updated::service::ServiceError::NotAuthorized
    ));
}
