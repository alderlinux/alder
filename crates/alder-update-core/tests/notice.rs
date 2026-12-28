//! Claim U8 (`no_stale_ready_notice`, #1430): once the machine boots into digest `d`, no
//! "Update ready" notification for `d` is raised or left unread.

use std::collections::BTreeSet;

use alder_domain::ImageDigest;
use alder_fileops::{MemFs, Path};
use alder_update_core::{
    ActiveNotice, BootcStatus, Conditions, Deployment, Driver, FakeSystem, Input, NoticeAction,
    NoticeState, Origin, RecordFile, Signature,
};
use proptest::prelude::*;

fn d(n: u8) -> ImageDigest {
    ImageDigest::parse(&format!("sha256:{}", format!("{n:02x}").repeat(32))).expect("a digest")
}

fn dep(n: u8, version: Option<&str>) -> Deployment {
    Deployment {
        digest: d(n),
        version: version.map(str::to_owned),
    }
}

fn status(
    booted: u8,
    staged: Option<u8>,
    rollback: Option<u8>,
    rollback_queued: bool,
) -> BootcStatus {
    BootcStatus {
        booted: dep(booted, Some(&format!("26.12.{booted}"))),
        staged: staged.map(|s| dep(s, Some(&format!("26.12.{s}")))),
        rollback: rollback.map(|r| dep(r, Some(&format!("26.12.{r}")))),
        rollback_queued,
        origin: Some(Origin {
            image: "registry.example/alder:testing".to_owned(),
            transport: "registry".to_owned(),
        }),
        signature: Signature::ContainerPolicy,
    }
}

#[test]
fn update_core_no_stale_ready_notice_clears_on_boot() {
    let mut state = NoticeState::new();

    // Machine is on 0, update 1 is staged -> show once.
    let staged = status(0, Some(1), None, false);
    assert_eq!(
        state.reconcile(&staged),
        NoticeAction::Show {
            deployment: dep(1, Some("26.12.1")),
            replaces_id: 0,
        }
    );
    state.mark_shown(d(1), 42);

    // Polling again while still on 0 with 1 staged -> no duplicate notification.
    assert_eq!(state.reconcile(&staged), NoticeAction::None);

    // Machine reboots into 1 -> stale notice 42 must be cleared immediately.
    let booted = status(1, None, Some(0), false);
    assert_eq!(
        state.reconcile(&booted),
        NoticeAction::Clear(ActiveNotice {
            digest: d(1),
            id: 42,
        })
    );
    assert_eq!(state.active(), None);

    // Subsequent polls never re-raise a notice for 1.
    assert_eq!(state.reconcile(&booted), NoticeAction::None);
    assert_eq!(
        state.reconcile(&status(1, Some(1), Some(0), false)),
        NoticeAction::None
    );
}

#[test]
fn update_core_no_stale_ready_notice_across_reboot_restart() {
    // Session restarts after reboot with persisted active notice (id=77, digest=1).
    let mut state = NoticeState::resume(
        Some(ActiveNotice {
            digest: d(1),
            id: 77,
        }),
        vec![d(1)],
    );

    // First status after reboot shows we are now booted into 1.
    let after_boot = status(1, None, Some(0), false);
    assert_eq!(
        state.reconcile(&after_boot),
        NoticeAction::Clear(ActiveNotice {
            digest: d(1),
            id: 77,
        })
    );
    assert_eq!(state.active(), None);

    // Never re-raised on subsequent checks.
    assert_eq!(state.reconcile(&after_boot), NoticeAction::None);
}

#[test]
fn update_core_no_stale_ready_notice_ignores_staged_equal_to_booted() {
    let mut state = NoticeState::new();
    let weird = status(2, Some(2), Some(1), false);
    assert_eq!(state.reconcile(&weird), NoticeAction::None);
    assert_eq!(state.active(), None);

    // If an active notice existed for 2, reconciling against booted=2 clears it even if staged=2.
    let mut active_state = NoticeState::resume(
        Some(ActiveNotice {
            digest: d(2),
            id: 9,
        }),
        vec![d(2)],
    );
    assert_eq!(
        active_state.reconcile(&weird),
        NoticeAction::Clear(ActiveNotice {
            digest: d(2),
            id: 9,
        })
    );
    assert_eq!(active_state.active(), None);
}

#[test]
fn update_core_no_stale_ready_notice_clears_on_rollback_queued() {
    let mut state = NoticeState::new();
    let staged = status(0, Some(1), Some(9), false);
    assert!(matches!(
        state.reconcile(&staged),
        NoticeAction::Show { .. }
    ));
    state.mark_shown(d(1), 15);

    // Rollback queued while 1 was active -> clear immediately.
    let rolling_back = status(0, Some(1), Some(9), true);
    assert_eq!(
        state.reconcile(&rolling_back),
        NoticeAction::Clear(ActiveNotice {
            digest: d(1),
            id: 15,
        })
    );
    assert_eq!(state.active(), None);
}

#[test]
fn update_core_no_stale_ready_notice_driver_stage_reboot_cycle() {
    let fs = MemFs::build()
        .folder("/var/lib/alder-update")
        .finish()
        .expect("fixture");
    let file = RecordFile::new(
        fs,
        Path::parse("/var/lib/alder-update/record.json").expect("path"),
    );
    let (mut driver, _) = Driver::start(FakeSystem::new(d(0), d(1)), file).expect("start");

    // Stage d(1) via driver.
    driver
        .send(Input::Tick(Conditions::default()))
        .expect("tick");
    driver.run().expect("run");

    let mut notice = NoticeState::new();
    let staged_status = driver.ports_mut().status.clone();
    let action = notice.reconcile(&staged_status);
    assert!(matches!(
        action,
        NoticeAction::Show {
            deployment,
            replaces_id: 0
        } if deployment.digest == d(1)
    ));
    notice.mark_shown(d(1), 101);

    // Reboot into d(1) and restart the driver.
    let (mut system, file) = driver.into_parts();
    system.boot(true);
    let (mut driver, _) = Driver::start(system, file).expect("restart");
    driver.send(Input::Look).expect("look");
    driver.run().expect("run");

    let booted_status = driver.last_status().expect("status").clone();
    assert_eq!(booted_status.booted.digest, d(1));
    assert_eq!(
        notice.reconcile(&booted_status),
        NoticeAction::Clear(ActiveNotice {
            digest: d(1),
            id: 101,
        })
    );
    assert_eq!(notice.active(), None);

    // Another tick while booted on d(1) with newest == d(1) never re-notifies.
    driver
        .send(Input::Tick(Conditions::default()))
        .expect("tick");
    driver.run().expect("run");
    let latest = driver.last_status().expect("status").clone();
    assert_eq!(notice.reconcile(&latest), NoticeAction::None);
}

#[derive(Clone, Debug)]
enum NoticeStep {
    Reconcile {
        booted: u8,
        staged: Option<u8>,
        rollback_queued: bool,
    },
    UserClosed,
    RestartSession,
}

fn arb_step() -> impl Strategy<Value = NoticeStep> {
    prop_oneof![
        8 => (0u8..5, prop::option::of(0u8..5), any::<bool>()).prop_map(
            |(booted, staged, rollback_queued)| NoticeStep::Reconcile {
                booted,
                staged,
                rollback_queued,
            }
        ),
        1 => Just(NoticeStep::UserClosed),
        1 => Just(NoticeStep::RestartSession),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    /// Claim U8 property test:
    /// 1. Once a digest `d` has ever been booted, `Show` is never emitted for `d` again and
    ///    `active` is never `Some(d)` after reconciling against a status where `booted == d`.
    /// 2. If `active` was holding `d` when `booted == d` arrives, `Clear` is emitted immediately.
    /// 3. No digest is ever announced (`Show`) more than once (U5 + U8).
    #[test]
    fn update_core_no_stale_ready_notice_property(steps in prop::collection::vec(arb_step(), 0..100)) {
        let mut state = NoticeState::new();
        let mut next_id: u32 = 1;
        let mut ever_booted: BTreeSet<ImageDigest> = BTreeSet::new();
        let mut ever_shown: BTreeSet<ImageDigest> = BTreeSet::new();

        for step in steps {
            match step {
                NoticeStep::Reconcile {
                    booted,
                    staged,
                    rollback_queued,
                } => {
                    let prev_active = state.active().cloned();
                    let st = status(booted, staged, None, rollback_queued);
                    ever_booted.insert(st.booted.digest.clone());
                    let action = state.reconcile(&st);

                    match &action {
                        NoticeAction::Show { deployment, .. } => {
                            prop_assert!(
                                !ever_booted.contains(&deployment.digest),
                                "U8: showed notice for already-booted digest {}",
                                deployment.digest
                            );
                            prop_assert!(
                                ever_shown.insert(deployment.digest.clone()),
                                "U5: showed notice twice for {}",
                                deployment.digest
                            );
                            prop_assert!(!rollback_queued, "U8: showed notice while rollback queued");
                            let id = next_id;
                            next_id = next_id.saturating_add(1);
                            state.mark_shown(deployment.digest.clone(), id);
                        }
                        NoticeAction::Clear(cleared) => {
                            prop_assert_eq!(prev_active.as_ref(), Some(cleared));
                        }
                        NoticeAction::None => {}
                    }

                    // If we had an active notice for the booted digest, it MUST have been cleared
                    // or replaced (never left active for the booted digest).
                    if let Some(active) = state.active() {
                        prop_assert_ne!(
                            &active.digest,
                            &st.booted.digest,
                            "U8: stale notice remained active after booting into {}",
                            st.booted.digest
                        );
                        prop_assert!(!rollback_queued, "U8: active notice left while rollback queued");
                    }
                    if prev_active.as_ref().is_some_and(|a| a.digest == st.booted.digest) {
                        prop_assert!(
                            !matches!(action, NoticeAction::None),
                            "U8: active notice for newly booted digest was not cleared"
                        );
                    }
                }
                NoticeStep::UserClosed => {
                    if let Some(active) = state.active().cloned() {
                        state.mark_closed(active.id);
                    }
                }
                NoticeStep::RestartSession => {
                    let active = state.active().cloned();
                    let suppressed = state.suppressed().to_vec();
                    state = NoticeState::resume(active, suppressed);
                }
            }
        }
    }
}
