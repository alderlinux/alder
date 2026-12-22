"""Private operator records for a trusted local First Boot workspace."""

import hashlib
import os
import re
import select
import stat
import sys
import termios
from enum import Enum
from pathlib import Path

import drives

EXPECTED = Path("expected.iso.txt")
RECEIPT = Path("reviewed.cancel")
ANSWER_SECONDS = 300


class Guest(Enum):
    """Fixed media and target profiles. Names are part of the cancel-v2 format."""

    TCG6 = ("tcg", "max", "6144")
    KVM6 = ("kvm", "host", "6144")
    KVM32 = ("kvm", "host", "32768")


class Incomplete(Exception):
    """Observation not made, timeout, or operator stopped."""


def read_record(path):
    fd = os.open(path, os.O_PATH | os.O_NOFOLLOW)
    try:
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid()
                or info.st_mode & 0o077 or info.st_nlink != 1):
            raise ValueError("expected private operator record")
        with open(f"/proc/self/fd/{fd}", "rb") as record:
            return record.read(256)
    finally:
        os.close(fd)


def expected():
    info = Path.cwd().stat()
    if info.st_uid != os.getuid() or info.st_mode & 0o077:
        raise ValueError("use a private working directory")
    record = read_record(EXPECTED)
    if not re.fullmatch(rb"[1-9][0-9]{0,18} [0-9a-f]{64}\n", record):
        raise ValueError("invalid expected ISO record")
    return record


def receipt(identity, guest, *, scsi=False):
    if not isinstance(guest, Guest):
        raise TypeError("unknown guest profile")
    fields = [guest.name.lower(), *drives.controller(scsi)]
    for disk in (drives.TARGET, drives.OTHER):
        fields.extend([str(disk.gib), disk.device(scsi)])
    profile = hashlib.sha256("\0".join(fields).encode()).hexdigest()
    return f"cancel-v2 {profile} ".encode() + identity


def require_cancel(record):
    if read_record(RECEIPT) != record:
        raise ValueError("cancellation review mismatch")


def refuse_existing_cancel():
    """A cancellation needs a private directory with no receipt of any kind."""
    if os.path.lexists(RECEIPT):
        raise ValueError(f"{RECEIPT} already exists: one candidate and profile per private directory; "
                         "use a fresh private directory")


def save_cancel(record):
    fd = os.open(RECEIPT, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "wb") as file:
        file.write(record)


def confirm(observation, token):
    """Ask on the terminal and accept only a line typed after the question.

    Input already queued on the terminal (type-ahead, a paste while a guest
    ran) is discarded first. Not a terminal, or a failed discard, is Incomplete.
    The answer is read from the descriptor itself, never from a buffer.
    """
    try:
        fd = sys.stdin.fileno()
        if not os.isatty(fd):
            raise Incomplete
        termios.tcflush(fd, termios.TCIFLUSH)
    except (OSError, ValueError, termios.error) as error:
        raise Incomplete from error
    print(f"{observation} Type {token} to confirm, FAIL for an observed failure, or stop.", flush=True)
    if not select.select([fd], [], [], ANSWER_SECONDS)[0]:
        raise Incomplete
    try:
        answer = os.read(fd, 64)
    except OSError as error:
        raise Incomplete from error
    if answer == b"FAIL\n":
        raise ValueError("operator observed failure")
    if answer != token.encode() + b"\n":
        raise Incomplete
