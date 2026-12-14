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
from pathlib import Path

OVMF = Path("/usr/share/OVMF")
CODE = OVMF / "OVMF_CODE_4M.fd"
VARS = OVMF / "OVMF_VARS_4M.fd"
TARGET = "target.raw"
BYSTANDER = "bystander.raw"
GIB = 1024**3
TARGET_GIB = 64
BYSTANDER_GIB = 16
HEADROOM_GIB = 4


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
            print("media.iso", info.st_size, "SHA256", digest, flush=True)
    finally:
        os.close(fd)


def fingerprints(directory, stage):
    result = {}
    for name in (TARGET, BYSTANDER):
        path = directory / name
        info = path.lstat()
        if not stat.S_ISREG(info.st_mode):
            raise ValueError(f"not a regular disk: {name}")
        with path.open("rb") as disk:
            digest = hashlib.file_digest(disk, "sha256").hexdigest()
        result[name] = (info.st_ino, info.st_size, digest)
        print(stage, name, info.st_size, "SHA256", digest, flush=True)
    return result


def launch(directory, *, media):
    store = "media-vars.fd" if media else "cold-vars.fd"
    with VARS.open("rb") as template, (directory / store).open("xb") as fresh:
        shutil.copyfileobj(template, fresh)
    args = [
        "/usr/bin/qemu-system-x86_64", "-no-user-config", "-nodefaults",
        "-machine", "q35,accel=tcg", "-cpu", "max", "-smp", "4", "-m", "6144",
        "-nic", "none", "-monitor", "none", "-serial", "none", "-parallel", "none",
        "-display", "gtk,gl=off", "-device", "virtio-vga",
        "-device", "qemu-xhci", "-device", "usb-tablet",
        "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={CODE}",
        "-drive", f"if=pflash,unit=1,format=raw,file={store}",
        "-drive", f"if=none,id=target,format=raw,file={TARGET}",
        "-device", "virtio-blk-pci,drive=target,serial=ALDER-TARGET",
    ]
    if media:
        args += [
            "-no-reboot",
            "-drive", f"if=none,id=other,format=raw,file={BYSTANDER}",
            "-device", "virtio-blk-pci,drive=other,serial=DO-NOT-SELECT",
            "-drive", "if=none,id=cd,media=cdrom,format=raw,readonly=on,file=media.iso",
            "-device", "ide-cd,drive=cd,bootindex=1",
        ]
    env = {k: os.environ[k] for k in ("XDG_RUNTIME_DIR", "WAYLAND_DISPLAY") if k in os.environ}
    env.update(GDK_BACKEND="wayland", HOME=str(directory))
    # Compare the disks even on nonzero exit; a failed launch never advances.
    return run_vm(args, directory, env)


def run_vm(args, directory, env):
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
        child = subprocess.Popen(args, cwd=directory, env=env, stdin=subprocess.DEVNULL)
        try:
            while not interrupted and status is None:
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


def rehearse(mode, iso):
    if os.geteuid() == 0 or os.getuid() == 0:
        raise ValueError("refusing to run as root")
    if not CODE.is_file() or not VARS.is_file():
        raise ValueError(f"need {CODE} and {VARS}")
    with tempfile.TemporaryDirectory(prefix="alder-rehearsal-", dir="/var/tmp") as temp:
        directory = Path(temp)
        copy_iso(iso, directory)
        with (directory / TARGET).open("xb") as target:
            target.truncate(TARGET_GIB * GIB)
        with (directory / BYSTANDER).open("xb") as other:
            other.truncate(BYSTANDER_GIB * GIB)
            other.seek(8 * GIB)
            other.write(b"Alder rehearsal bystander")

        print("Target: ALDER-TARGET (64 GiB). Leave DO-NOT-SELECT (16 GiB) alone.")
        if mode == "cancel":
            print("Cancel before commitment and shut down the guest.")
        before = fingerprints(directory, "before")
        status = launch(directory, media=True)
        after = fingerprints(directory, "after")
        for name in before:
            if before[name][:2] != after[name][:2]:
                raise ValueError(f"{name} replaced or resized")
        if before[BYSTANDER] != after[BYSTANDER]:
            raise ValueError("bystander changed")
        if status:
            raise ValueError(f"media QEMU exited with status {status}")
        if mode == "cancel":
            if before[TARGET] != after[TARGET]:
                raise ValueError("target changed during cancellation")
            print("Both disk contents unchanged.")
            return
        if before[TARGET] == after[TARGET]:
            raise ValueError("target unchanged; skipping cold boot")
        (directory / "media.iso").unlink()
        (directory / BYSTANDER).unlink()
        print("Bystander unchanged. Starting target alone with fresh firmware variables.", flush=True)
        status = launch(directory, media=False)
        if status:
            raise ValueError(f"cold boot QEMU exited with status {status}")


def interrupt(signum, frame):
    raise KeyboardInterrupt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("cancel", "boot"))
    parser.add_argument("iso", type=Path)
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, interrupt)
    signal.signal(signal.SIGHUP, interrupt)
    try:
        rehearse(args.mode, args.iso)
    except (OSError, ValueError) as error:
        sys.exit(f"rehearsal failed: {error}")
    except KeyboardInterrupt:
        sys.exit("interrupted; discard this run")


if __name__ == "__main__":
    main()
