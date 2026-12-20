"""Check the private ISO's containers-storage metadata in a disposable inspector.

Call with the root of the read-only live filesystem, not the host. The store that
is checked is the one that root's own `storage.conf` files name, and only if nothing
else can supply the image name (see `locate_store`). Only the layout observed in
#1002 is supported. Does not verify file contents, prove what bootc deploys,
authenticate a publisher or read the installer's process environment.
"""

import base64
import hashlib
import json
import os
import posixpath
import re
import stat
import tomllib
from pathlib import Path
from typing import NamedTuple

TAG = "localhost/alder:private-8198625"
TAR = "application/vnd.oci.image.layer.v1.tar"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return "sha256:" + hashlib.sha256(data).hexdigest()


IMAGE_KEYS = frozenset(
    [
        "id",
        "digest",
        "names",
        "names-history",
        "layer",
        "mapped-layers",
        "metadata",
        "big-data-names",
        "big-data-sizes",
        "big-data-digests",
        "created",
        "flags",
    ]
)
LAYER_KEYS = frozenset(
    [
        "id",
        "names",
        "parent",
        "metadata",
        "mountlabel",
        "created",
        "compressed-diff-digest",
        "compressed-size",
        "diff-digest",
        "toc-digest",
        "diff-size",
        "compression",
        "uidset",
        "gidset",
        "flags",
        "uidmap",
        "gidmap",
        "big-data-names",
    ]
)
STORAGE_KEYS = frozenset(
    [
        "driver",
        "driver_priority",
        "runroot",
        "imagestore",
        "graphroot",
        "rootless_storage_path",
        "transient_store",
        "options",
    ]
)
OPTION_KEYS = frozenset(
    ["imagestore", "additionalimagestores", "additionallayerstores"]
)
DEFAULT_GRAPHROOT = "/var/lib/containers/storage"
# Fedora 45's rootful vendor drop-in names this as an additional image store. On the real medium
# it holds only lock files (#1247), so it can supply no image; any other store is refused.
VENDOR_EMPTY_STORE = "/usr/lib/containers/storage"
VENDOR_STORE_FILES = frozenset(["images.lock", "layers.lock"])
CONFIG_ENVIRONMENT = (b"CONTAINERS_STORAGE_CONF", b"STORAGE_OPTS", b"STORAGE_DRIVER")


class Inspection(NamedTuple):
    local: str
    config: str
    largest_tar_bytes: int
    graphroot: str = DEFAULT_GRAPHROOT


def strict_json(data, fold):
    """Parse as Go's decoder would read it, but refuse what it would silently merge.

    encoding/json matches struct fields case-insensitively and keeps the last
    duplicate. Python keeps the exact key, so such an object is read differently
    by the helper and by containers-storage. Reject it. `fold` also rejects keys
    that differ only in case; use it for storage records, not for label maps.
    """

    def pairs(items):
        keys = [key for key, _ in items]
        require(len(set(keys)) == len(keys), "duplicate key")
        require(
            not fold or len({key.lower() for key in keys}) == len(keys),
            "case-variant key",
        )
        return dict(items)

    try:
        return json.loads(data.decode("utf-8"), object_pairs_hook=pairs)
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ValueError("invalid JSON") from error


def canonical(obj, known, what):
    """A key that only matches a known field case-insensitively is read by Go, not by us."""
    require(isinstance(obj, dict), what + " is not an object")
    lowered = {key.lower() for key in known}
    for key in obj:
        require(key in known or key.lower() not in lowered, f"case-variant {what} key")


def lookup(root, *parts, kind=stat.S_ISREG):
    """Path below `root` with no symlink on the way, which must be of the given kind."""
    path = Path(root)
    require(path.is_dir() and not path.is_symlink(), "invalid root")
    for part in parts:
        require(part not in ("", ".", "..") and "/" not in part, "invalid path")
        path = path / part
        try:
            info = os.lstat(path)
        except FileNotFoundError as error:
            raise ValueError("missing store file") from error
        require(not stat.S_ISLNK(info.st_mode), "symlink in store path")
    require(kind(info.st_mode), "unexpected file type")
    return path


def exists(root, *parts):
    try:
        os.lstat(Path(root).joinpath(*parts))
    except FileNotFoundError:
        return False
    return True


def read(root, *parts):
    return lookup(root, *parts).read_bytes()


def merge(base, extra):
    for key, value in extra.items():
        if isinstance(value, dict) and isinstance(base.get(key), dict):
            merge(base[key], value)
        else:
            base[key] = value


def storage_config(root):
    """Merge root's storage.conf the way containers/storage v1.25.1 does for uid 0.

    The first of /etc and /usr/share main files wins; every `.conf` in the drop-in
    directories (the `rootful` ones and the plain ones, /etc over /usr/share, same
    name replaced) is merged over it in name order. A root user's own configuration
    would take precedence and is refused. Symlinks and unreadable TOML are refused.
    """
    require(
        not any(
            exists(root, "root", ".config", "containers", name)
            for name in ("storage.conf", "storage.conf.d", "storage.rootful.conf.d")
        ),
        "user storage configuration",
    )
    config = {}
    for tree in (("etc", "containers"), ("usr", "share", "containers")):
        if exists(root, *tree, "storage.conf"):
            merge(config, toml(read(root, *tree, "storage.conf")))
            break
    named = {}
    for tree in reversed((("etc", "containers"), ("usr", "share", "containers"))):
        for directory in ("storage.rootful.conf.d", "storage.conf.d"):
            if not exists(root, *tree, directory):
                continue
            folder = lookup(root, *tree, directory, kind=stat.S_ISDIR)
            for entry in os.scandir(folder):
                if entry.name.endswith(".conf"):
                    named[entry.name] = read(root, *tree, directory, entry.name)
    for name in sorted(named):
        merge(config, toml(named[name]))
    return config


def toml(data):
    try:
        return tomllib.loads(data.decode("utf-8"))
    except (UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise ValueError("invalid storage configuration") from error


def empty_vendor_store(root):
    """Refuse the vendor additional store unless it provably holds no image.

    It must be a real directory inside `root` (no symlink on the way) holding at
    most the two lock files, as regular files: no `*.json` row, no `overlay-*`
    directory, nothing else. A missing directory is ambiguous and is refused.
    """
    folder = lookup(root, *VENDOR_EMPTY_STORE.split("/")[1:], kind=stat.S_ISDIR)
    with os.scandir(folder) as entries:
        for entry in entries:
            require(
                entry.name in VENDOR_STORE_FILES
                and stat.S_ISREG(entry.stat(follow_symlinks=False).st_mode),
                "additional store",
            )


def locate_store(root):
    """Return the graph root, relative to `root`, that is the only possible source.

    Fails closed on every setting that adds a second place to look, moves the
    store or changes the driver (the driver names the `overlay-*` directories),
    on spellings only Go's TOML decoder would accept and on any trace of the
    environment overrides the library honours (`CONTAINERS_STORAGE_CONF`,
    `STORAGE_OPTS`, `STORAGE_DRIVER`) in /etc or the systemd units.
    """
    config = storage_config(root)
    canonical(config, {"storage"}, "storage table")
    storage = config.get("storage", {})
    require(isinstance(storage, dict), "invalid storage table")
    canonical(storage, STORAGE_KEYS, "storage")
    options = storage.get("options", {})
    require(isinstance(options, dict), "invalid storage options")
    canonical(options, OPTION_KEYS, "storage options")
    require(storage.get("driver") == "overlay", "driver is not overlay")
    require(storage.get("driver_priority", []) in ([], ["overlay"]), "driver priority")
    require(
        not storage.get("imagestore") and not options.get("imagestore"), "image store"
    )
    require(options.get("additionallayerstores", []) == [], "additional store")
    graphroot = storage.get("graphroot", DEFAULT_GRAPHROOT)
    extra = options.get("additionalimagestores", [])
    if extra != [VENDOR_EMPTY_STORE]:
        require(extra == [], "additional store")
    else:
        require(graphroot != VENDOR_EMPTY_STORE, "additional store")
        empty_vendor_store(root)
    require(storage.get("transient_store", False) is False, "transient store")
    require(
        isinstance(graphroot, str)
        and graphroot.startswith("/")
        and "$" not in graphroot
        and "\0" not in graphroot
        and posixpath.normpath(graphroot) == graphroot
        and not graphroot.startswith("//"),
        "unsupported graph root",
    )
    for tree in ("etc", "usr/lib/systemd"):
        if not exists(root, *tree.split("/")):
            continue
        for folder, names, files in os.walk(Path(root) / tree):
            for name in files + names:
                info = os.lstat(Path(folder) / name)
                if stat.S_ISREG(info.st_mode):
                    data = (Path(folder) / name).read_bytes()
                    require(
                        not any(item in data for item in CONFIG_ENVIRONMENT),
                        "environment override",
                    )
    return graphroot


def verify(root, expected):
    """Return the local manifest and config digests, never a substitute source."""
    result = inspect_store(root, expected)
    return result.local, result.config


def inspect_store(root, expected):
    """Also report the largest declared uncompressed layer, not a RAM floor.

    `root` is the live filesystem root; the store is whatever its configuration
    resolves to, never a path chosen by the caller.
    """
    require(re.fullmatch(r"sha256:[0-9a-f]{64}", expected), "invalid source digest")
    graphroot = locate_store(root)
    base = tuple(graphroot.split("/")[1:])
    lookup(root, *base, kind=stat.S_ISDIR)
    imagedir = (*base, "overlay-images")
    lookup(root, *imagedir, kind=stat.S_ISDIR)
    [row] = strict_json(read(root, *imagedir, "images.json"), fold=True)
    canonical(row, IMAGE_KEYS, "image")
    require(row["names"] == [TAG] and row["digest"] == expected, "wrong payload")
    require(not row.get("mapped-layers"), "mapped layers")
    require(re.fullmatch(r"[0-9a-f]{64}", row["id"]), "invalid image ID")
    image = (*imagedir, row["id"])
    lookup(root, *image, kind=stat.S_ISDIR)

    def blob(key, wanted):
        name = "=" + base64.b64encode(key.encode("ascii")).decode("ascii")
        data = read(root, *image, name)
        require(digest(data) == wanted == row["big-data-digests"][key], "blob mismatch")
        return data

    source = strict_json(blob("manifest-" + expected, expected), fold=False)
    default = read(root, *image, "manifest")
    local = digest(default)
    require(local == row["big-data-digests"]["manifest"], "wrong local manifest")
    require(default == blob("manifest-" + local, local), "wrong keyed manifest")
    unpacked = strict_json(default, fold=False)
    for manifest in (source, unpacked):
        distinct(manifest, "manifest")
        distinct(manifest["config"], "manifest")
        for layer in manifest["layers"]:
            distinct(layer, "manifest")
    original = source.pop("layers")
    layers = unpacked.pop("layers")
    require(source == unpacked, "non-layer manifest difference")
    config = "sha256:" + row["id"]
    require(source["config"]["digest"] == config, "wrong configuration")
    data = blob(config, config)
    require(len(data) == source["config"]["size"], "wrong configuration size")
    document = strict_json(data, fold=False)
    distinct(document, "configuration")
    distinct(document["rootfs"], "configuration")
    ids = document["rootfs"]["diff_ids"]

    # The final gzip descriptor became a tar descriptor in local storage.
    # The source manifest commits to the configuration and hence all diff IDs.
    require(ids and len(ids) == len(original) == len(layers), "layer count")
    require(original[:-1] == layers[:-1], "unexpected layer rewrite")
    require(original[-1]["mediaType"] == TAR + "+gzip", "unexpected source format")
    # volatile-layers.json is read as well and would add candidate layers.
    layerdir = (*base, "overlay-layers")
    lookup(root, *layerdir, kind=stat.S_ISDIR)
    require(
        not exists(root, *layerdir, "volatile-layers.json"), "volatile layer records"
    )
    records = strict_json(read(root, *layerdir, "layers.json"), fold=True)
    for record in records:
        canonical(record, LAYER_KEYS, "layer")
    by_id = {item["id"]: item for item in records}
    require(len(ids) == len(records) == len(by_id), "unexpected storage records")
    cursor = row["layer"]
    for diff, layer in zip(reversed(ids), reversed(layers), strict=True):
        record = by_id.pop(cursor)
        require(layer["mediaType"] == TAR, "unexpected local format")
        require(diff == layer["digest"] == record["diff-digest"], "wrong layer")
        # The reader finds layers by digest, compressed ones included, not by the
        # parent chain walked here. A compressed identity must be this layer's own.
        require(
            record.get("compressed-diff-digest", diff) in ("", diff),
            "wrong compressed digest",
        )
        size = layer["size"]
        require(
            type(size) is int
            and type(record["diff-size"]) is int
            and size == record["diff-size"]
            and size >= 0,
            "wrong layer size",
        )
        stored = record.get("compressed-size", 0)
        require(type(stored) is int and stored in (0, size), "wrong compressed size")
        cursor = record.get("parent")
    require(not cursor, "extra parent")
    return Inspection(local, config, max(layer["size"] for layer in layers), graphroot)


def distinct(obj, what):
    """Descriptor objects are read case-insensitively by Go; refuse case-variant keys."""
    require(isinstance(obj, dict), what + " is not an object")
    require(len({key.lower() for key in obj}) == len(obj), "case-variant key")
