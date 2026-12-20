"""Private First Boot rehearsal (#1007). Not an installer."""

import argparse
import hashlib
import os
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path
from time import monotonic

import bystander
import drives
import review

OVMF = Path("/usr/share/OVMF")
CODE = OVMF / "OVMF_CODE_4M.fd"
VARS = OVMF / "OVMF_VARS_4M.fd"
TARGET = "target.raw"
BYSTANDER = bystander.DISK
GIB = 1024**3
TARGET_GIB = drives.TARGET.gib
BYSTANDER_GIB = drives.OTHER.gib
HEADROOM_GIB = 4


@contextmanager
def io_limit():
    """Bound local copy/hash work, never a VM or child acquisition."""
    def expired(signum, frame):
        raise review.Incomplete

    previous = signal.signal(signal.SIGALRM, expired)
    try:
        signal.alarm(1800)
        yield
    finally:
        signal.alarm(0)
        signal.signal(signal.SIGALRM, previous)


def copy_iso(source, directory):
    if source.suffix.lower() != ".iso":
        raise ValueError("expected a regular .iso file")
    # Pin the inode without opening a device or blocking on a FIFO. Only
    # reopen a checked regular file, never the caller's path, for reading.
    fd = os.open(source, os.O_PATH | os.O_NOFOLLOW)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode):
            raise ValueError("expected a regular ISO, not a link or device")
        with open(f"/proc/self/fd/{fd}", "rb") as iso:
            iso.seek(16 * 2048 + 1)
            if iso.read(5) != b"CD001" or info.st_size % 2048:
                raise ValueError("expected ISO 9660 media")
            required = info.st_size + (TARGET_GIB + BYSTANDER_GIB + HEADROOM_GIB) * GIB
            if shutil.disk_usage(directory).free < required:
                raise ValueError(f"need {required} free bytes in {directory.parent}")
            iso.seek(0)
            remaining = info.st_size
            with (directory / "media.iso").open("x+b") as copy:
                while remaining:
                    chunk = iso.read(min(remaining, 1024**2))
                    if not chunk:
                        raise ValueError("ISO size changed during copy")
                    copy.write(chunk)
                    remaining -= len(chunk)
                if iso.read(1):
                    raise ValueError("ISO size changed during copy")
                copy.seek(0)
                digest = hashlib.file_digest(copy, "sha256").hexdigest()
            (directory / "media.iso").chmod(0o400)
            return f"{info.st_size} {digest}\n".encode()
    finally:
        os.close(fd)


@io_limit()
def fingerprints(directory):
    result = {}
    for name in (TARGET, BYSTANDER):
        path = directory / name
        info = path.lstat()
        if not stat.S_ISREG(info.st_mode):
            raise ValueError(f"not a regular disk: {name}")
        with path.open("rb") as disk:
            digest = hashlib.file_digest(disk, "sha256").hexdigest()
        result[name] = (info.st_ino, info.st_size, digest)

    return result


def launch(directory, *, media, guest, scsi=False):
    accelerator, cpu, memory = guest.value
    store = "media-vars.fd" if media else "cold-vars.fd"
    with VARS.open("rb") as template, (directory / store).open("xb") as fresh:
        shutil.copyfileobj(template, fresh)
    args = [
        "/usr/bin/qemu-system-x86_64", "-no-user-config", "-nodefaults",
        "-machine", f"q35,accel={accelerator}",
        "-cpu", cpu, "-smp", "4", "-m", memory,
        "-nic", "none", "-monitor", "none", "-serial", "none", "-parallel", "none",
        "-display", "gtk,gl=off", "-device", "virtio-vga",
        "-device", "qemu-xhci", "-device", "usb-tablet",
        "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={CODE}",
        "-drive", f"if=pflash,unit=1,format=raw,file={store}",
        "-drive", f"if=none,id=target,format=raw,file={TARGET}",
        *drives.controller(scsi),
        "-device", drives.TARGET.device(scsi),
    ]
    if media:
        args += [
            "-no-reboot",
            "-drive", f"if=none,id=other,format=raw,file={BYSTANDER}",
            "-device", drives.OTHER.device(scsi),
            "-drive", "if=none,id=cd,media=cdrom,format=raw,readonly=on,file=media.iso",
            "-device", "ide-cd,drive=cd,bootindex=1",
        ]
    env = {k: os.environ[k] for k in ("XDG_RUNTIME_DIR", "WAYLAND_DISPLAY") if k in os.environ}
    env.update(GDK_BACKEND="wayland", HOME=str(directory))
    # Compare the disks even on nonzero exit; a failed launch never advances.
    return run_vm(args, directory, env)


def run_vm(args, directory, env, *, seconds=5400):
    # A raising handler could lose the child inside Popen. Record signals
    # instead of masking them (the child would inherit the mask).
    interrupted = False

    def defer(signum, frame):
        nonlocal interrupted
        interrupted = True

    previous = {}
    try:
        for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
            previous[sig] = signal.signal(sig, defer)
        status = None
        deadline = monotonic() + seconds
        child = subprocess.Popen(args, cwd=directory, env=env, stdin=subprocess.DEVNULL)
        try:
            while not interrupted and status is None:
                if monotonic() >= deadline:
                    raise review.Incomplete
                try:
                    status = child.wait(timeout=1)
                except subprocess.TimeoutExpired:
                    pass
        finally:
            if status is None:
                child.kill()
                child.wait()
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)
    if interrupted:
        raise KeyboardInterrupt
    return status


def check_disks(directory, before, mode, *, scsi=False):
    after = fingerprints(directory)
    for name in before:
        if before[name][:2] != after[name][:2]:
            raise ValueError(f"{name} replaced or resized")
    changed = before[TARGET] != after[TARGET]
    intact = before[BYSTANDER] == after[BYSTANDER]
    print("Target bytes changed" if changed else "Target bytes unchanged", flush=True)
    print("PASS bystander bytes" if intact else "FAIL bystander bytes", flush=True)
    # Even a changed bystander can still boot. Report both observations.
    bystander.verify(directory, CODE, VARS, run_vm, scsi=scsi)
    print("PASS independent EFI after", flush=True)
    if not intact:
        raise ValueError("bystander changed")
    if mode == "cancel" and changed:
        raise ValueError("target changed during cancellation")
    return changed


def rehearse(mode, iso, *, guest=review.Guest.TCG6, scsi=False):
    if os.geteuid() == 0 or os.getuid() == 0:
        raise ValueError("refusing to run as root")
    if not CODE.is_file() or not VARS.is_file():
        raise ValueError(f"need {CODE} and {VARS}")
    if mode not in ("cancel", "boot"):
        raise ValueError("unknown rehearsal mode")
    identity = review.expected()
    record = review.receipt(identity, guest, scsi=scsi)
    if mode == "boot":
        review.require_cancel(record)
    else:
        review.refuse_existing_cancel()
    with tempfile.TemporaryDirectory(prefix="alder-rehearsal-", dir="/var/tmp") as temp:
        directory = Path(temp)
        with io_limit():
            if copy_iso(iso, directory) != identity:
                raise ValueError("ISO identity mismatch")
        print("PASS ISO size and SHA-256", flush=True)
        with (directory / TARGET).open("xb") as target:
            target.truncate(TARGET_GIB * GIB)
        bystander.prepare(directory)
        bystander.verify(directory, CODE, VARS, run_vm, scsi=scsi)
        print("PASS independent EFI before", flush=True)

        print(f"Target: {drives.TARGET.identify(scsi)}. "
              f"Leave {drives.OTHER.identify(scsi)} alone.", flush=True)
        if mode == "cancel":
            print("Cancel before commitment and shut down the guest.")
        before = fingerprints(directory)
        try:
            status = launch(directory, media=True, guest=guest, scsi=scsi)
        except (review.Incomplete, KeyboardInterrupt):
            # run_vm has reaped the media guest. Preservation evidence is still
            # useful, but even a clean comparison cannot complete this run.
            check_disks(directory, before, mode, scsi=scsi)
            raise
        changed = check_disks(directory, before, mode, scsi=scsi)
        if status:
            raise ValueError(f"media QEMU exited with status {status}")
        if mode == "cancel":
            print("PASS target unchanged")
            review.confirm("Reviewed target-only plan and cancelled before commitment?", "CANCELLED")
            review.save_cancel(record)
            return
        if not changed:
            raise ValueError("target unchanged; skipping cold boot")
        review.confirm("Installer reported success on the selected encrypted target?", "INSTALLED")
        (directory / "media.iso").unlink()
        (directory / BYSTANDER).unlink()
        print("Bystander unchanged. Starting target alone with fresh firmware variables.", flush=True)
        for number in (1, 2):
            print(f"Cold boot {number}: unlock, sign in to Alder and shut down.", flush=True)
            status = launch(directory, media=False, guest=guest, scsi=scsi)
            if status:
                raise ValueError(f"cold boot QEMU exited with status {status}")
            review.confirm("Observed unlock, ordinary Alder login and clean shutdown?", "SIGNED-IN")
            (directory / "cold-vars.fd").unlink()


def interrupt(signum, frame):
    raise KeyboardInterrupt


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("mode", choices=("cancel", "boot"))
    parser.add_argument("iso", type=Path)
    profiles = parser.add_mutually_exclusive_group()
    profiles.add_argument("--kvm", dest="guest", action="store_const", const=review.Guest.KVM32,
                          help="reviewed host CPU, 32 GiB, no fallback")
    profiles.add_argument("--kvm-6g", dest="guest", action="store_const", const=review.Guest.KVM6,
                          help="reviewed host CPU, 6 GiB comparison, no fallback")
    parser.set_defaults(guest=review.Guest.TCG6)
    parser.add_argument("--scsi", action="store_true", help="fixed Virtio SCSI pair; match full WWN")
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, interrupt)
    signal.signal(signal.SIGHUP, interrupt)
    try:
        rehearse(args.mode, args.iso, guest=args.guest, scsi=args.scsi)
    except ValueError as error:
        sys.exit(f"FAIL: {error}")
    except (KeyboardInterrupt, review.Incomplete, OSError, subprocess.SubprocessError):
        sys.exit("INCOMPLETE: check prerequisites, private records and observations; discard run")
    print(f"PASS {args.mode} observation; not release qualification")


if __name__ == "__main__":
    main()
