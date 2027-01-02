//! Design sketch — Step 4 world before Step 5 crate wiring.
//!
//! Executable verification suite (`W5`, `W8`, `W9`) for the 2027 Alder Reset:
//! - Truly exhaustive small-scope BFS on both cleaved daemon planes (`depth_pruned == 0`,
//!   `!bound_hit`, `exhausted == true`), plus a negative cutoff test proving a cap sets
//!   `depth_pruned > 0 && !exhausted`.
//! - 10,000-schedule `proptest` interleaving registry tag swaps, Dark/broken boot rollback,
//!   `alder-lockd` `SIGKILL` death, repeat typists, and display/setting drift + recovery.
//! - 7 standing `W5` single-bug mutants each tripping its own dedicated `Violation` (or `FROE-F001`).
//! - Real `TracedFs` (`W8`) checked by `froe check --strict-hubs --facts` with 0 errors and
//!   0 warnings on BOTH `alder-updated.froe.toml` and `alder-lockd.froe.toml`, plus proof
//!   that a planted `~/.config/` write is refused with `FROE-F001`.

use std::collections::{BTreeSet, VecDeque};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use alder_reset_world::oracle::{Violation, check_transition};
use alder_reset_world::traced_fs::{encode_facts_jsonl, replay_lockd_verbs, replay_updated_verbs};
use alder_reset_world::world::{
    Action, Digest, DisplayMode, Key, Mutant, SettingVal, Typist, WorldState, step,
};
use proptest::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("rust-world lives at models/reset-2027/rust-world")
        .to_path_buf()
}

fn require_froe_bin() -> PathBuf {
    let bin = env::var_os("FROE_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("froe"));
    let ok = Command::new(&bin)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(
        ok,
        "FROE_BIN ({}) is missing or failed --version; set FROE_BIN to the froe binary",
        bin.display()
    );
    bin
}

#[derive(Debug)]
struct BfsReport {
    states_visited: usize,
    transitions_checked: usize,
    depth_pruned: usize,
    bound_hit: bool,
    exhausted: bool,
}

/// Honest BFS explorer: `WorldState` contains NO step counter, `depth_pruned` is counted
/// before skipping any state past `max_depth`, and `exhausted` is true iff the queue drains
/// with `depth_pruned == 0 && !bound_hit`.
fn run_bfs(
    actions: &[Action],
    max_depth: Option<usize>,
    state_cap: usize,
    mutant: Mutant,
) -> (BfsReport, Option<Violation>) {
    let init = WorldState::initial();
    let mut visited: BTreeSet<WorldState> = BTreeSet::new();
    let mut queue: VecDeque<(WorldState, usize)> = VecDeque::new();
    visited.insert(init.clone());
    queue.push_back((init, 0));

    let mut transitions_checked = 0usize;
    let mut depth_pruned = 0usize;
    let mut bound_hit = false;

    while let Some((state, depth)) = queue.pop_front() {
        for &action in actions {
            let next = step(&state, action, mutant);
            transitions_checked += 1;
            if let Some(violation) = check_transition(&state, action, &next) {
                return (
                    BfsReport {
                        states_visited: visited.len(),
                        transitions_checked,
                        depth_pruned,
                        bound_hit,
                        exhausted: false,
                    },
                    Some(violation),
                );
            }
            if !visited.contains(&next) {
                if let Some(limit) = max_depth
                    && depth + 1 > limit
                {
                    depth_pruned += 1;
                    continue;
                }
                if visited.len() >= state_cap {
                    bound_hit = true;
                    continue;
                }
                visited.insert(next.clone());
                queue.push_back((next, depth + 1));
            }
        }
    }

    let exhausted = depth_pruned == 0 && !bound_hit;
    (
        BfsReport {
            states_visited: visited.len(),
            transitions_checked,
            depth_pruned,
            bound_hit,
            exhausted,
        },
        None,
    )
}

fn update_plane_actions() -> Vec<Action> {
    vec![
        Action::MoveRegistryTag(Digest::InstalledGood),
        Action::MoveRegistryTag(Digest::SignedGoodB),
        Action::MoveRegistryTag(Digest::SignedBrokenDesk),
        Action::MoveRegistryTag(Digest::SignedDark),
        Action::MoveRegistryTag(Digest::UnsignedEvil),
        Action::FetchAndVerify,
        Action::StagePinned {
            tamper_staged_digest: false,
        },
        Action::StagePinned {
            tamper_staged_digest: true,
        },
        Action::RebootAndBootHealth,
        Action::FinishDarkBootRollback,
        Action::TypeKey {
            who: Typist::Owner,
            key: Key::CharA,
        },
    ]
}

fn lock_and_display_plane_actions() -> Vec<Action> {
    vec![
        Action::RequestLock,
        Action::LockdCarryLock,
        Action::BlankScreen,
        Action::KillLockd,
        Action::RestartLockd,
        Action::Unlock {
            pam_ok: false,
            is_root: false,
        },
        Action::Unlock {
            pam_ok: true,
            is_root: false,
        },
        Action::Unlock {
            pam_ok: false,
            is_root: true,
        },
        Action::TypeKey {
            who: Typist::Owner,
            key: Key::CharA,
        },
        Action::TypeKey {
            who: Typist::PasserBy,
            key: Key::Enter,
        },
        Action::DriftDisplayOrSetting {
            display: DisplayMode::DualMonitor4k,
            setting: SettingVal::DefaultLight,
            unreadable: false,
        },
        Action::DriftDisplayOrSetting {
            display: DisplayMode::Builtin1080p,
            setting: SettingVal::NightWarm,
            unreadable: true,
        },
        Action::ObserveDisplaysAndSettings,
        Action::RecoverDisplaysAndSettings,
    ]
}

#[test]
fn exhaustive_bfs_both_cleaved_planes_reach_complete_closure() {
    let (upd_report, upd_err) = run_bfs(&update_plane_actions(), None, 50_000, Mutant::None);
    assert_eq!(upd_err, None, "update plane BFS violated oracle");
    assert_eq!(upd_report.depth_pruned, 0);
    assert!(!upd_report.bound_hit);
    assert!(upd_report.exhausted);
    assert!(upd_report.states_visited >= 20);

    let (lock_report, lock_err) = run_bfs(
        &lock_and_display_plane_actions(),
        None,
        50_000,
        Mutant::None,
    );
    assert_eq!(lock_err, None, "lock/display plane BFS violated oracle");
    assert_eq!(lock_report.depth_pruned, 0);
    assert!(!lock_report.bound_hit);
    assert!(lock_report.exhausted);
    assert!(lock_report.states_visited >= 50);

    eprintln!(
        "BFS exhausted: update_plane={} states ({} transitions), lock_display_plane={} states ({} transitions)",
        upd_report.states_visited,
        upd_report.transitions_checked,
        lock_report.states_visited,
        lock_report.transitions_checked
    );
}

#[test]
fn bfs_negative_cutoff_proves_honest_depth_pruning() {
    let (report, err) = run_bfs(&update_plane_actions(), Some(1), 50_000, Mutant::None);
    assert_eq!(err, None);
    assert!(
        report.depth_pruned > 0,
        "depth limit 1 must record non-zero depth_pruned"
    );
    assert!(
        !report.exhausted,
        "truncated BFS must report exhausted = false"
    );
}

fn arb_digest() -> impl Strategy<Value = Digest> {
    prop_oneof![
        Just(Digest::InstalledGood),
        Just(Digest::SignedGoodB),
        Just(Digest::SignedBrokenDesk),
        Just(Digest::SignedDark),
        Just(Digest::UnsignedEvil),
    ]
}

fn arb_action() -> impl Strategy<Value = Action> {
    prop_oneof![
        arb_digest().prop_map(Action::MoveRegistryTag),
        Just(Action::FetchAndVerify),
        any::<bool>().prop_map(|t| Action::StagePinned {
            tamper_staged_digest: t,
        }),
        Just(Action::RebootAndBootHealth),
        Just(Action::FinishDarkBootRollback),
        Just(Action::RequestLock),
        Just(Action::LockdCarryLock),
        Just(Action::BlankScreen),
        Just(Action::KillLockd),
        Just(Action::RestartLockd),
        (any::<bool>(), any::<bool>())
            .prop_map(|(pam_ok, is_root)| Action::Unlock { pam_ok, is_root }),
        (
            prop_oneof![Just(Typist::Owner), Just(Typist::PasserBy)],
            prop_oneof![Just(Key::CharA), Just(Key::Enter)],
        )
            .prop_map(|(who, key)| Action::TypeKey { who, key }),
        (
            prop_oneof![
                Just(DisplayMode::Builtin1080p),
                Just(DisplayMode::DualMonitor4k)
            ],
            prop_oneof![Just(SettingVal::DefaultLight), Just(SettingVal::NightWarm)],
            any::<bool>(),
        )
            .prop_map(|(display, setting, unreadable)| {
                Action::DriftDisplayOrSetting {
                    display,
                    setting,
                    unreadable,
                }
            }),
        Just(Action::ObserveDisplaysAndSettings),
        Just(Action::RecoverDisplaysAndSettings),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    #[test]
    fn proptest_10000_interleaved_schedules_preserve_all_objectives(
        schedule in prop::collection::vec(arb_action(), 1..32)
    ) {
        let mut state = WorldState::initial();
        for action in schedule {
            let next = step(&state, action, Mutant::None);
            let violation = check_transition(&state, action, &next);
            prop_assert_eq!(
                violation,
                None,
                "oracle failed on action {:?} from {:?}",
                action,
                state
            );
            state = next;
        }
    }
}

fn replay_expect_violation(schedule: &[Action], mutant: Mutant) -> Violation {
    let mut state = WorldState::initial();
    for &action in schedule {
        let next = step(&state, action, mutant);
        if let Some(v) = check_transition(&state, action, &next) {
            return v;
        }
        state = next;
    }
    panic!("mutant {mutant:?} was NOT caught by the independent oracle!");
}

#[test]
fn w5_all_seven_standing_mutants_trip_distinct_named_violations() {
    let mut seen = BTreeSet::new();

    // 1. BootcRePullsLiveTag -> Violation::UnverifiedImageStaged
    let v1 = replay_expect_violation(
        &[
            Action::MoveRegistryTag(Digest::SignedGoodB),
            Action::FetchAndVerify,
            Action::MoveRegistryTag(Digest::UnsignedEvil),
            Action::StagePinned {
                tamper_staged_digest: false,
            },
        ],
        Mutant::BootcRePullsLiveTag,
    );
    assert_eq!(v1, Violation::UnverifiedImageStaged);
    assert!(seen.insert(v1));

    // 2. SkipPostStageDigestVerify -> Violation::PostStageDigestMismatch
    let v2 = replay_expect_violation(
        &[
            Action::MoveRegistryTag(Digest::SignedGoodB),
            Action::FetchAndVerify,
            Action::StagePinned {
                tamper_staged_digest: true,
            },
        ],
        Mutant::SkipPostStageDigestVerify,
    );
    assert_eq!(v2, Violation::PostStageDigestMismatch);
    assert!(seen.insert(v2));

    // 3. RollbackDropsLastKnownGood -> Violation::KnownGoodDeploymentLost
    let v3 = replay_expect_violation(
        &[
            Action::MoveRegistryTag(Digest::SignedGoodB),
            Action::FetchAndVerify,
            Action::StagePinned {
                tamper_staged_digest: false,
            },
        ],
        Mutant::RollbackDropsLastKnownGood,
    );
    assert_eq!(v3, Violation::KnownGoodDeploymentLost);
    assert!(seen.insert(v3));

    // 4. LockdDeathDropsLockRequest -> Violation::FailOpenOnLockdDeath
    let v4 = replay_expect_violation(
        &[Action::RequestLock, Action::KillLockd],
        Mutant::LockdDeathDropsLockRequest,
    );
    assert_eq!(v4, Violation::FailOpenOnLockdDeath);
    assert!(seen.insert(v4));

    // 5. PreGreeterDarkLeaksKey -> Violation::UnauthKeyLeakInClosedState
    // Also proves repeat typists (Owner typed while Open first) are STILL caught!
    let v5 = replay_expect_violation(
        &[
            Action::TypeKey {
                who: Typist::Owner,
                key: Key::CharA,
            },
            Action::MoveRegistryTag(Digest::SignedDark),
            Action::FetchAndVerify,
            Action::StagePinned {
                tamper_staged_digest: false,
            },
            Action::RebootAndBootHealth,
            Action::TypeKey {
                who: Typist::Owner,
                key: Key::Enter,
            },
        ],
        Mutant::PreGreeterDarkLeaksKey,
    );
    assert_eq!(v5, Violation::UnauthKeyLeakInClosedState);
    assert!(seen.insert(v5));

    // 6. DisplayDriftReportedSettled -> Violation::DriftReportedSettled
    let v6 = replay_expect_violation(
        &[
            Action::DriftDisplayOrSetting {
                display: DisplayMode::DualMonitor4k,
                setting: SettingVal::DefaultLight,
                unreadable: false,
            },
            Action::ObserveDisplaysAndSettings,
        ],
        Mutant::DisplayDriftReportedSettled,
    );
    assert_eq!(v6, Violation::DriftReportedSettled);
    assert!(seen.insert(v6));

    assert_eq!(
        seen.len(),
        6,
        "all 6 state-machine W5 mutants must trip distinct Violations"
    );

    // 7. UndeclaredHomeWrite -> refused by real froe check --strict-hubs --facts with FROE-F001
    let froe = require_froe_bin();
    let tmp = TempDir::new().expect("tempdir");
    let bad_facts = replay_updated_verbs(tmp.path(), Mutant::UndeclaredHomeWrite)
        .expect("replay mutant updated verbs");
    let bad_jsonl = encode_facts_jsonl(&bad_facts).expect("encode bad facts");
    let bad_facts_path = tmp.path().join("bad-facts.jsonl");
    fs::write(&bad_facts_path, bad_jsonl).expect("write bad facts");

    let manifest = repo_root().join("docs/reset-2027/froe/alder-updated.froe.toml");
    let out = Command::new(&froe)
        .args([
            "check",
            "--strict-hubs",
            "--json",
            "--facts",
            bad_facts_path.to_str().expect("utf8 path"),
            manifest.to_str().expect("utf8 manifest"),
        ])
        .output()
        .expect("run froe check on mutant");
    assert!(
        !out.status.success(),
        "UndeclaredHomeWrite must be refused by froe check"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("FROE-F001"),
        "expected FROE-F001 in froe output, got: {stdout}"
    );
}

fn assert_froe_clean_zero_warnings(froe: &Path, manifest: &Path, facts_path: &Path) {
    let out = Command::new(froe)
        .args([
            "check",
            "--strict-hubs",
            "--json",
            "--facts",
            facts_path.to_str().expect("utf8 facts path"),
            manifest.to_str().expect("utf8 manifest path"),
        ])
        .output()
        .expect("run froe check --strict-hubs --facts");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "froe check failed for {}:\nstdout: {stdout}\nstderr: {stderr}",
        manifest.display()
    );
    let doc: Value = serde_json::from_str(&stdout).expect("parse froe --json output");
    let diagnostics = doc["diagnostics"]
        .as_array()
        .expect("froe JSON must carry diagnostics array");
    assert!(
        diagnostics.is_empty(),
        "expected 0 errors and 0 warnings for {}, got: {diagnostics:#?}",
        manifest.display()
    );
    assert_eq!(
        doc["cleave"]["evidence"]["facts_supplied"].as_bool(),
        Some(true),
        "froe check must confirm --facts were supplied"
    );
    assert_eq!(
        doc["cleave"]["evidence"]["verified_multi_store_verbs"],
        doc["cleave"]["evidence"]["multi_store_atomic_verbs"],
        "all multi-store atomic verbs must be backed by observed facts"
    );
}

#[test]
fn w8_traced_fs_passes_froe_zero_warnings_and_refuses_home_write() {
    let froe = require_froe_bin();
    let root = repo_root();
    let tmp = TempDir::new().expect("tempdir");

    // 1. alder-updated clean TracedFs replay -> 0 errors, 0 warnings!
    let upd_facts =
        replay_updated_verbs(&tmp.path().join("updated"), Mutant::None).expect("replay updated");
    let upd_jsonl = encode_facts_jsonl(&upd_facts).expect("encode updated facts");
    let upd_facts_path = tmp.path().join("alder-updated-facts.jsonl");
    fs::write(&upd_facts_path, &upd_jsonl).expect("write updated facts");
    assert_froe_clean_zero_warnings(
        &froe,
        &root.join("docs/reset-2027/froe/alder-updated.froe.toml"),
        &upd_facts_path,
    );

    // 2. alder-lockd clean TracedFs replay -> 0 errors, 0 warnings!
    let lock_facts =
        replay_lockd_verbs(&tmp.path().join("lockd"), Mutant::None).expect("replay lockd");
    let lock_jsonl = encode_facts_jsonl(&lock_facts).expect("encode lockd facts");
    let lock_facts_path = tmp.path().join("alder-lockd-facts.jsonl");
    fs::write(&lock_facts_path, &lock_jsonl).expect("write lockd facts");
    assert_froe_clean_zero_warnings(
        &froe,
        &root.join("docs/reset-2027/froe/alder-lockd.froe.toml"),
        &lock_facts_path,
    );

    // 3. Planted undeclared ~/.config/ write on alder-lockd is also refused with FROE-F001!
    let bad_lock_facts =
        replay_lockd_verbs(&tmp.path().join("lockd-bad"), Mutant::UndeclaredHomeWrite)
            .expect("replay bad lockd");
    let bad_lock_path = tmp.path().join("alder-lockd-bad-facts.jsonl");
    fs::write(
        &bad_lock_path,
        encode_facts_jsonl(&bad_lock_facts).expect("encode bad lockd facts"),
    )
    .expect("write bad lockd facts");
    let out = Command::new(&froe)
        .args([
            "check",
            "--strict-hubs",
            "--json",
            "--facts",
            bad_lock_path.to_str().expect("utf8 path"),
            root.join("docs/reset-2027/froe/alder-lockd.froe.toml")
                .to_str()
                .expect("utf8 manifest"),
        ])
        .output()
        .expect("run froe check on bad lockd facts");
    assert!(
        !out.status.success(),
        "planted ~/.config/ write in alder-lockd must be refused"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("FROE-F001"),
        "expected FROE-F001 for alder-lockd home write, got: {stdout}"
    );
}
