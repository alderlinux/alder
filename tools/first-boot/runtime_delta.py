"""Compare two quiescent runtime views inside the disposable offline builder only."""

import hashlib
import os
import stat
from collections import defaultdict
from pathlib import Path

SCRIPT = Path('usr/libexec/alder-private-observer.py')
UNIT = Path('usr/lib/systemd/system/alder-private-observer.service')
WANTS = UNIT.parent / 'anaconda.target.wants'
LINK = WANTS / UNIT.name
EXPECTED = {SCRIPT, UNIT, LINK}
PARENTS = {parent for path in EXPECTED for parent in path.parents}


def require(condition, category):
    if not condition:
        raise ValueError(category)


def check_images(stock, derived):
    """Podman image inspect records. Caller separately verifies identities and inputs."""
    for field in ('Id', 'Digest'):
        require(stock[field] and derived[field] and stock[field] != derived[field], 'image identities')
    require(isinstance(stock['Config'], dict) and stock['Config'] == derived['Config'],
            'execution configuration')
    require(stock['Architecture'] == derived['Architecture'] == 'amd64'
            and stock['Os'] == derived['Os'] == 'linux', 'image platform')
    layers = stock['RootFS']['Layers']
    extra = derived['RootFS']['Layers']
    require(isinstance(layers, list) and isinstance(extra, list) and layers and extra[:-1] == layers
            and all(isinstance(layer, str) and layer for layer in extra), 'expected a single additional layer')


def attributes(path):
    return {key: os.getxattr(path, key, follow_symlinks=False)
            for key in os.listxattr(path, follow_symlinks=False)}


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').digest()


def check_added(root, context, added, owner):
    require(added in (EXPECTED, EXPECTED | {WANTS}), 'unexpected additions')
    for key in added:
        path = root / key
        info = path.lstat()
        require((info.st_uid, info.st_gid) == owner, 'new owner')
        attrs = attributes(path)
        require(not attrs or (set(attrs) == {'security.selinux'} and attrs == attributes(path.parent)),
                'new attributes')
        if key == WANTS:
            require(info.st_mode == stat.S_IFDIR | 0o755, 'wants directory')
        elif key == LINK:
            require(stat.S_ISLNK(info.st_mode) and os.readlink(path) == '../' + UNIT.name,
                    'wants link')
        else:
            require(info.st_mode == stat.S_IFREG | 0o644 and info.st_nlink == 1, 'new file mode')
            source = context / ('observer.py' if key == SCRIPT else UNIT.name)
            require(stat.S_ISREG(source.lstat().st_mode) and digest(source) == digest(path),
                    'new file content')


def compare(stock, derived, context, *, owner=(0, 0)):
    """Return (compared paths, changed ancestor directory times), not names or data.

    Trusted builder only: both image mounts must be stable, with no running
    containers, binds or concurrent writes. Never walk through a child symlink.
    """
    for root in (stock, derived, context):
        require(root != Path('/') and root.resolve() == root and root.is_dir(), 'invalid root')
    require(not stock.samefile(derived), 'same mount')
    added = set()
    times = 0
    count = 0
    groups = [defaultdict(list), defaultdict(list)]
    todo = [Path('.')]
    while todo:
        key = todo.pop()
        a, b = stock / key, derived / key
        old, new = a.lstat(), b.lstat()
        count += 1
        for field in ('st_mode', 'st_uid', 'st_gid', 'st_rdev'):
            require(getattr(old, field) == getattr(new, field), 'metadata')
        require(attributes(a) == attributes(b), 'extended attributes')
        directory = stat.S_ISDIR(old.st_mode)
        if old.st_mtime_ns != new.st_mtime_ns:
            require(directory and key in PARENTS, 'modification time')
            times += 1
        if directory:
            left, right = set(os.listdir(a)), set(os.listdir(b))
            require(left <= right, 'removed path')
            for name in right - left:
                extra = key / name
                added.add(extra)
                if extra == WANTS:
                    folder = derived / extra
                    require(stat.S_ISDIR(folder.lstat().st_mode) and os.listdir(folder) == [LINK.name],
                            'wants contents')
                    added.add(LINK)
            todo.extend(key / name for name in sorted(left))
            continue
        require(old.st_nlink == new.st_nlink, 'link count')
        if old.st_nlink > 1:
            for group, info in zip(groups, (old, new), strict=True):
                group[info.st_dev, info.st_ino].append(key)
        if stat.S_ISREG(old.st_mode):
            require(old.st_size == new.st_size and digest(a) == digest(b), 'content')
        if stat.S_ISLNK(old.st_mode):
            require(os.readlink(a) == os.readlink(b), 'link destination')
    require(sorted(groups[0].values()) == sorted(groups[1].values()), 'hardlink groups')
    check_added(derived, context, added, owner)
    return count, times
