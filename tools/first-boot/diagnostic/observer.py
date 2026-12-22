"""Private installer only. Read one local log, emit finite labels, never its contents."""

import os
import re
import stat
import time

LOG = '/tmp/packaging.log'
LIMIT = 16 * 1024 * 1024
LINE = 16 * 1024
MODULE = b'anaconda.modules.payloads.payload.rpm_ostree.installation:'
DEBUG = b'DEBUG:' + MODULE
INIT = b'DEBUG:anaconda.modules.common:The configuration is loaded from: '


def classify(line):
    """Match the pinned Payloads module's default Python logging format only."""
    if line.startswith(INIT):
        return {'MODULE_INIT'}
    if line == DEBUG + b'Run the bootc based installation':
        return {'DEPLOY_STARTED'}
    if line == DEBUG + b'Executing bootc install command':
        return {'COMMAND_STAGE'}
    if line == b'INFO:' + MODULE + b'Bootc deploy complete':
        return {'DEPLOY_RETURNED'}
    prefix = DEBUG + b'bootc output: '
    if not line.startswith(prefix):
        return set()
    message = line[len(prefix):].lower()
    codes = {'OUTPUT'}
    if re.search(rb'\bos error 28\b', message):
        codes.add('NO_SPACE')
    for term, code in (
        (b'layers needed', 'LAYERS'),
        (b'getblob', 'GET_BLOB'),
        (b'getrawblob', 'GET_BLOB'),
        (b'/var/tmp/', 'VAR_TMP_PATH'),
        (b'no space left on device', 'NO_SPACE'),
        (b'cannot allocate memory', 'ALLOC_FAILED'),
        (b'out of memory', 'OUT_OF_MEMORY'),
        (b'permission denied', 'DENIED'),
        (b'digest mismatch', 'DIGEST_MISMATCH'),
        (b'checksum mismatch', 'CHECKSUM_MISMATCH'),
        (b'no such file or directory', 'MISSING_PATH'),
        (b'read-only file system', 'READ_ONLY'),
        (b'input/output error', 'IO_ERROR'),
        (b'error:', 'ERROR'),
    ):
        if term in message:
            codes.add(code)
    if {'VAR_TMP_PATH', 'NO_SPACE'} <= codes:
        codes.add('VAR_TMP_PATH_AND_NO_SPACE_SAME_LINE')
    return codes


def open_log():
    # Pin a regular, root-owned log before reading. Never follow a planted
    # symlink, block on a FIFO or open a device in the shared live /tmp.
    fd = os.open(LOG, os.O_PATH | os.O_NOFOLLOW)
    try:
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or info.st_nlink != 1
                or stat.S_IMODE(info.st_mode) != 0o600):
            raise PermissionError
        return open(f'/proc/self/fd/{fd}', 'rb')
    finally:
        os.close(fd)


def observe(stream, deadline, pause=time.sleep):
    yield 'LOG_OPEN'
    pending = b''
    remaining = LIMIT
    command = False
    while remaining:
        if time.monotonic() >= deadline:
            yield 'TIME_LIMIT'
            return
        info = os.fstat(stream.fileno())
        if not os.path.samestat(info, os.stat(LOG, follow_symlinks=False)):
            yield 'LOG_REPLACED'
            return
        if stream.tell() > info.st_size:
            yield 'LOG_TRUNCATED'
            return
        data = stream.read(min(65536, remaining))
        if not data:
            if command:
                space = os.statvfs('/var/tmp')
                if space.f_bavail * space.f_frsize < 64 * 1024**2:
                    yield 'VAR_TMP_BELOW_64_MIB_AFTER_COMMAND_MARKER'
            pause(0.5)
            continue
        remaining -= len(data)
        lines = (pending + data).split(b'\n')
        pending = lines.pop()
        if len(pending) > LINE or any(len(line) > LINE for line in lines):
            yield 'LINE_LIMIT'
            return
        for line in lines:
            codes = classify(line)
            yield from sorted(codes)
            if 'COMMAND_STAGE' in codes:
                command = True
            if 'DEPLOY_RETURNED' in codes:
                return
    yield 'LOG_LIMIT'


def main():
    print('OBSERVER_STARTED', flush=True)
    deadline = time.monotonic() + 70 * 60
    for _ in range(600):
        try:
            stream = open_log()
        except (FileNotFoundError, PermissionError):
            time.sleep(1)
            continue
        with stream:
            seen = set()
            for code in observe(stream, deadline):
                if code not in seen:
                    print(code, flush=True)
                    seen.add(code)
        return
    print('NO_LOG', flush=True)


if __name__ == '__main__':
    try:
        main()
    except OSError:
        print('OBSERVATION_INCOMPLETE', flush=True)
        raise SystemExit(1) from None
