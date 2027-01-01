#!/usr/bin/env python3
"""Soundness & single-guard mutant calibration runner for AlderDesktop.als.

WITHDRAWN DIRECTION: the model describes the desk proposed on 31 December 2026, which Alder is not
building. Passing here is not evidence about Alder as it is being built, and the mutants below were
picked by hand. See docs/rfcs/2027-01-01-settled-direction.md and
https://github.com/alderlinux/alder/issues/1578. Uses $ALLOY_BIN, or `alloy` on PATH.

Verifies the Two Non-Negotiable Alloy Soundness Laws live with Alloy 6.2.0:
  1. Base model passes (`HappyPath_*` SAT, all 7 `check` assertions UNSAT).
  2. Non-Tautology probes (`m00_no_transitions` keeping `init`, and `m01_no_init_no_transitions`):
     EVERY SINGLE ONE of the 7 assertions flips from UNSAT to SAT (zero transition-independent asserts).
  3. True Single-Guard Perturbation Mutants (`m01`..`m26`, covering all Fable `m10..m81` audit cases
     plus `grove_pill` title-scraping, `xwayland-satellite` proxy leak, and `alder-tab-bridge` bugs):
     every single-mechanism mutation flips its exact target assertion from UNSAT to SAT.
"""
from __future__ import annotations

import concurrent.futures as cf
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

ALLOY = shutil.which(os.environ.get("ALLOY_BIN", "alloy"))
if not ALLOY:
    sys.exit("calibrate: no Alloy: set $ALLOY_BIN or put `alloy` on PATH")
MODEL = pathlib.Path(__file__).resolve().parent / "AlderDesktop.als"

ASSERTIONS = [
    "A1_KernelProvenanceUnspoofableByTitleOrAppId",
    "A3_FourStratumOrthogonalityAndReconstruction",
    "A4_DeadMansSwitchRetainsConfirmedAndStickyReverts",
    "A5_OneWayConfigDisjointAndStoreSymlinksIntact",
    "A7_SecretClipboardTombstonedAndMultiGenBackupIntact",
    "A7_TabBridgeExcludesIncognitoAndFocusesOwner",
    "A8_FailClosedLockSurvivesCrashAndHotplug",
]

MUTANTS: list[tuple[str, str, str, str]] = [
    # --- A1 Provenance & XWayland isolation ---
    (
        "m01_grove_pill_title_scraping_spoof",
        "A1_KernelProvenanceUnspoofableByTitleOrAppId",
        "  Desk.renderedGroveBadge' = { s: Surface, g: GroveName | g in classifyGrove[s] }",
        "  Desk.renderedGroveBadge' = { s: Surface, g: GroveName | g in (classifyGrove[s] + ((s.winTitle').spoofedGrovePrefix)) }",
    ),
    (
        "m02_xwayland_proxy_inherits_host_origin",
        "A1_KernelProvenanceUnspoofableByTitleOrAppId",
        "fun classifyOrigin[s: Surface]: one OriginKind {\n  (s.viaXWaylandProxy = True)\n    implies XWaylandUntrusted\n    else ((ownerCg.(s.peerCgroup)).kind)\n}",
        "fun classifyOrigin[s: Surface]: one OriginKind {\n  (ownerCg.(s.peerCgroup)).kind\n}",
    ),
    (
        "m03_m10_drop_cgroup_grove_iff",
        "A1_KernelProvenanceUnspoofableByTitleOrAppId",
        "  all m: CgroupMeta | (m.kind = GroveBoxOrigin) iff (some m.groveId)",
        "",
    ),
    # --- A3 Four-stratum orthogonality ---
    (
        "m04_m30_grip_gc_wipes_home",
        "A3_FourStratumOrthogonalityAndReconstruction",
        "  no Desk.gripStoreGarbage'\n  Desk.liveBox' = Desk.liveBox\n  unchangedSurfacesAndBadges\n  unchangedBoot\n  unchangedHome",
        "  no Desk.gripStoreGarbage'\n  Desk.liveBox' = Desk.liveBox\n  unchangedSurfacesAndBadges\n  unchangedBoot\n  no Desk.homeFiles'\n  Desk.homeCorrupted' = Desk.homeCorrupted",
    ),
    (
        "m05_m31_grip_rollback_touches_box_and_os",
        "A3_FourStratumOrthogonalityAndReconstruction",
        "  no Desk.gripStoreGarbage'\n  Desk.liveBox' = Desk.liveBox\n  unchangedSurfacesAndBadges\n  unchangedBoot",
        "  no Desk.gripStoreGarbage'\n  unchangedSurfacesAndBadges",
    ),
    (
        "m06_m32_groves_reset_rolls_grip",
        "A3_FourStratumOrthogonalityAndReconstruction",
        "pred grovesResetFromBoxSpec {\n  Desk.liveBox' = (Desk.boxManifest).materializedBox\n  Desk.activeGrip' = Desk.activeGrip\n  Desk.prevGrip' = Desk.prevGrip\n  Desk.gripStoreGarbage' = Desk.gripStoreGarbage",
        "pred grovesResetFromBoxSpec {\n  Desk.liveBox' = (Desk.boxManifest).materializedBox",
    ),
    # --- A4 Dead-man's switch (bootc + 15s display trial) ---
    (
        "m07_m40_stage_while_on_trial",
        "A4_DeadMansSwitchRetainsConfirmedAndStickyReverts",
        "  img in Desk.verifiedOs\n  Desk.bootedOs in Desk.confirmedOs",
        "  img in Desk.verifiedOs",
    ),
    (
        "m08_m41_stage_unverified_os",
        "A4_DeadMansSwitchRetainsConfirmedAndStickyReverts",
        "  no Desk.stagedOs\n  img in Desk.verifiedOs",
        "  no Desk.stagedOs",
    ),
    (
        "m09_m42_drop_sticky_reject_guard",
        "A4_DeadMansSwitchRetainsConfirmedAndStickyReverts",
        "  (img not in Desk.rejectedOs or Desk.userRequestedOs = img)",
        "",
    ),
    (
        "m10_m43_drop_reject_record_on_revert",
        "A4_DeadMansSwitchRetainsConfirmedAndStickyReverts",
        "    Desk.rejectedOs' = Desk.rejectedOs + Desk.bootedOs",
        "    Desk.rejectedOs' = Desk.rejectedOs",
    ),
    (
        "m11_m44_second_fail_never_reverts",
        "A4_DeadMansSwitchRetainsConfirmedAndStickyReverts",
        "    Desk.bootedOs' = Desk.rollbackOs\n    no Desk.rollbackOs'\n    no Desk.stagedOs'\n    Desk.stagedByUser' = False\n    Desk.bootTrialFails' = ZeroFails\n    Desk.rejectedOs' = Desk.rejectedOs + Desk.bootedOs",
        "    Desk.bootedOs' = Desk.bootedOs\n    Desk.rollbackOs' = Desk.rollbackOs\n    Desk.stagedOs' = Desk.stagedOs\n    Desk.stagedByUser' = Desk.stagedByUser\n    Desk.bootTrialFails' = OneFail\n    Desk.rejectedOs' = Desk.rejectedOs",
    ),
    (
        "m12_m45_chained_display_apply_overwrites_confirmed",
        "A4_DeadMansSwitchRetainsConfirmedAndStickyReverts",
        "pred applyDisplayModeTrial[nextMode: DisplayMode] {\n  nextMode != Desk.activeDisplayMode\n  Desk.activeDisplayMode' = nextMode\n  Desk.confirmedDisplayMode' = Desk.confirmedDisplayMode",
        "pred applyDisplayModeTrial[nextMode: DisplayMode] {\n  nextMode != Desk.activeDisplayMode\n  Desk.activeDisplayMode' = nextMode\n  Desk.confirmedDisplayMode' = Desk.activeDisplayMode",
    ),
    (
        "m13_m46_confirm_display_without_trial",
        "A4_DeadMansSwitchRetainsConfirmedAndStickyReverts",
        "pred confirmDisplayMode {\n  Desk.displayOnTrial = True",
        "pred confirmDisplayMode {",
    ),
    (
        "m14_m47_fail_revert_leaves_failed_image_staged",
        "A4_DeadMansSwitchRetainsConfirmedAndStickyReverts",
        "    Desk.bootedOs' = Desk.rollbackOs\n    no Desk.rollbackOs'\n    no Desk.stagedOs'",
        "    Desk.bootedOs' = Desk.rollbackOs\n    no Desk.rollbackOs'\n    Desk.stagedOs' = Desk.bootedOs",
    ),
    # --- A5 One-way config & symlink constant-complement ---
    (
        "m15_m50_write_unlinks_target_symlink",
        "A5_OneWayConfigDisjointAndStoreSymlinksIntact",
        "  no Desk.storeSymlinks[up]\n  Desk.userConfig' = Desk.userConfig ++ (up -> uv)\n  Desk.derivedBridges' = Desk.derivedBridges ++ (dp -> dv)\n  Desk.storeSymlinks' = Desk.storeSymlinks",
        "  Desk.userConfig' = Desk.userConfig ++ (up -> uv)\n  Desk.derivedBridges' = Desk.derivedBridges ++ (dp -> dv)\n  Desk.storeSymlinks' = Desk.storeSymlinks - (up -> StoreTarget)",
    ),
    (
        "m16_m51_drop_symlink_write_guard",
        "A5_OneWayConfigDisjointAndStoreSymlinksIntact",
        "  no Desk.storeSymlinks[up]",
        "",
    ),
    (
        "m17_m52_derive_bridge_into_user_config_domain",
        "A5_OneWayConfigDisjointAndStoreSymlinksIntact",
        "  Desk.derivedBridges' = Desk.derivedBridges ++ (dp -> dv)",
        "  Desk.derivedBridges' = Desk.derivedBridges ++ (up -> dv)",
    ),
    (
        "m18_m53_write_drops_all_store_symlinks",
        "A5_OneWayConfigDisjointAndStoreSymlinksIntact",
        "  Desk.storeSymlinks' = Desk.storeSymlinks\n  unchangedSurfacesAndBadges",
        "  no Desk.storeSymlinks'\n  unchangedSurfacesAndBadges",
    ),
    # --- A7 Clipboard, Multi-Gen Backup & Browser-Tab Bridge ---
    (
        "m19_m70_sensitive_clipboard_not_tombstoned",
        "A7_SecretClipboardTombstonedAndMultiGenBackupIntact",
        "  (offer.sensitiveHint = True)\n    implies Desk.clipRecallRing' = Desk.clipRecallRing\n    else Desk.clipRecallRing' = Desk.clipRecallRing + offer",
        "  Desk.clipRecallRing' = Desk.clipRecallRing + offer",
    ),
    (
        "m20_m71_single_gen_backup_overwrites_good_snapshot",
        "A7_SecretClipboardTombstonedAndMultiGenBackupIntact",
        "  Desk.backupHistory' = Desk.backupHistory + newSnap",
        "  Desk.backupHistory' = newSnap",
    ),
    (
        "m21_m72_unencrypted_backup_snapshot",
        "A7_SecretClipboardTombstonedAndMultiGenBackupIntact",
        "  newSnap.snapEncrypted = True\n  newSnap.snapCorrupted = True",
        "  newSnap.snapCorrupted = True",
    ),
    (
        "m22_tab_bridge_leaks_incognito_tab",
        "A7_TabBridgeExcludesIncognitoAndFocusesOwner",
        "  (t.incognito = True)\n    implies Desk.tabPickIndex' = Desk.tabPickIndex\n    else Desk.tabPickIndex' = Desk.tabPickIndex + t",
        "  Desk.tabPickIndex' = Desk.tabPickIndex + t",
    ),
    (
        "m23_tab_bridge_indexes_url_secrets",
        "A7_TabBridgeExcludesIncognitoAndFocusesOwner",
        "    else Desk.tabPickIndex' = Desk.tabPickIndex + t\n  Desk.tabIndexedUrlSecrets' = Desk.tabIndexedUrlSecrets\n  Desk.focusedWindow' = Desk.focusedWindow",
        "    else Desk.tabPickIndex' = Desk.tabPickIndex + t\n  Desk.tabIndexedUrlSecrets' = ((t.hasUrlSecret = True) implies (Desk.tabIndexedUrlSecrets + t) else Desk.tabIndexedUrlSecrets)\n  Desk.focusedWindow' = Desk.focusedWindow",
    ),
    (
        "m24_tab_jump_forgets_focus_owner_window",
        "A7_TabBridgeExcludesIncognitoAndFocusesOwner",
        "  Desk.activeBrowserTab' = t\n  Desk.focusedWindow' = t.ownerWindow",
        "  Desk.activeBrowserTab' = t\n  Desk.focusedWindow' = Desk.focusedWindow",
    ),
    # --- A8 Fail-closed session lock ---
    (
        "m25_m80_locker_crash_unlocks_session",
        "A8_FailClosedLockSurvivesCrashAndHotplug",
        "  Desk.lockClientAlive' = False\n  Desk.sessionLock' = Locked",
        "  Desk.lockClientAlive' = False\n  Desk.sessionLock' = Unlocked",
    ),
    (
        "m26_m81_hotplug_unlocks_session",
        "A8_FailClosedLockSurvivesCrashAndHotplug",
        "  Desk.connectedOutputs' = Desk.connectedOutputs + extOut\n  Desk.pendingNotices' = Desk.pendingNotices + n\n  Desk.sessionLock' = Desk.sessionLock",
        "  Desk.connectedOutputs' = Desk.connectedOutputs + extOut\n  Desk.pendingNotices' = Desk.pendingNotices + n\n  Desk.sessionLock' = Unlocked",
    ),
    (
        "m27_overlay_locker_paints_surfaces_when_client_dead",
        "A8_FailClosedLockSurvivesCrashAndHotplug",
        "  Desk.paintedSurfaces' = { o: outputsNext, s: surfacesNext | lockNext = Unlocked }",
        "  Desk.paintedSurfaces' = { o: outputsNext, s: surfacesNext | lockNext = Unlocked or Desk.lockClientAlive' = False }",
    ),
]


def replace_once(src: str, old: str, new: str, label: str) -> str:
    sec5 = src.index("// 5. Non-Tautological Temporal Domain Axiom Assertions")
    mech = src[:sec5]
    cnt = mech.count(old)
    if cnt != 1:
        raise RuntimeError(f"[{label}] expected snippet once before Section 5, found {cnt}:\n{old}")
    return mech.replace(old, new, 1) + src[sec5:]


def run_alloy(als_path: pathlib.Path, out_dir: pathlib.Path, cmd_name: str | None = None) -> dict:
    env = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY")}
    args = [str(ALLOY), "exec", "-f", "-s", "minisat", "-o", str(out_dir)]
    if cmd_name is not None:
        args.extend(["-c", cmd_name])
    args.append(str(als_path))
    proc = subprocess.run(args, env=env, capture_output=True, text=True)
    receipt = out_dir / "receipt.json"
    if not receipt.exists():
        raise RuntimeError(
            f"Alloy failed without receipt (rc={proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )
    data = json.loads(receipt.read_text())
    data["_rc"] = proc.returncode
    return data


def is_sat(cmd_entry: dict) -> bool:
    return bool(cmd_entry.get("solution"))


def make_m00_no_transitions(src: str) -> str:
    start = src.index("fact ExecutionTraces {")
    end = src.index("// ============================================================================\n// 5.")
    return src[:start] + "fact ExecutionTraces {\n  init\n}\n\n" + src[end:]


def make_m01_no_init_no_transitions(src: str) -> str:
    start = src.index("fact ExecutionTraces {")
    end = src.index("// ============================================================================\n// 5.")
    return src[:start] + src[end:]


def main() -> int:
    src = MODEL.read_text()
    with tempfile.TemporaryDirectory(prefix="alloy-alder-cal-") as tmp:
        tmp_path = pathlib.Path(tmp)

        print("=== 1. Base model (AlderDesktop.als) ===", flush=True)
        base_data = run_alloy(MODEL, tmp_path / "base")
        for name, entry in base_data["commands"].items():
            print(f"  {name}: {'SAT' if is_sat(entry) else 'UNSAT'} (expects={entry.get('expects')})", flush=True)
        if base_data["_rc"] != 0:
            print("FAIL: base model did not match all expects!", file=sys.stderr)
            return 1

        for probe_name, probe_src in [
            ("m00_no_transitions", make_m00_no_transitions(src)),
            ("m01_no_init_no_transitions", make_m01_no_init_no_transitions(src)),
        ]:
            print(f"\n=== 2. Non-tautology probe ({probe_name}) ===", flush=True)
            p_als = tmp_path / f"{probe_name}.als"
            p_als.write_text(probe_src)
            for inv in ASSERTIONS:
                res = run_alloy(p_als, tmp_path / f"{probe_name}_{inv}", inv)
                sat = is_sat(res["commands"][inv])
                print(f"  {probe_name} :: {inv}: {'SAT (non-tautological)' if sat else 'UNSAT (TAUTOLOGY!)'}", flush=True)
                if not sat:
                    print(f"FAIL: {inv} stayed UNSAT under {probe_name}!", file=sys.stderr)
                    return 1

        print("\n=== 3. True single-guard perturbation mutants (m01..m27) ===", flush=True)
        jobs: list[tuple[str, str, pathlib.Path, pathlib.Path]] = []
        for mname, target, old, new in MUTANTS:
            mals = tmp_path / f"{mname}.als"
            mals.write_text(replace_once(src, old, new, mname))
            jobs.append((mname, target, mals, tmp_path / f"out_{mname}"))

        def exec_job(job: tuple[str, str, pathlib.Path, pathlib.Path]) -> tuple[str, str, bool]:
            mname, target, mals, out_dir = job
            res = run_alloy(mals, out_dir, target)
            return mname, target, is_sat(res["commands"][target])

        failed = False
        with cf.ThreadPoolExecutor(max_workers=6) as pool:
            for mname, target, sat in pool.map(exec_job, jobs):
                print(f"  {mname} -> {target}: {'SAT (killed)' if sat else 'UNSAT (SURVIVED!)'}", flush=True)
                if not sat:
                    failed = True
        if failed:
            print("FAIL: one or more mutants survived!", file=sys.stderr)
            return 1

    print("\nPASS: AlderDesktop.als verified (base UNSAT, m00 & m01 all 7 SAT, all 27 mutants killed).", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
