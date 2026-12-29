#!/bin/sh
# Hash-based mtime reconciliation for Cargo incremental builds inside container cache mounts (#1548).
#
# Usage: touch-changed.sh <manifest> <path> [<path> ...]
#
# Container `COPY` can leave source files with mtimes older than cached build artifacts in
# `/src/target` (from git checkout) or fresh mtimes on every rebuild (causing unnecessary
# recompilation). This helper hashes regular files under the given paths against `<manifest>`
# (stored inside the Cargo target cache mount):
#   - Unchanged SHA-256 -> restores the recorded mtime so Cargo skips recompiling unchanged crates.
#   - New or changed SHA-256 -> stamps a strictly newer mtime (`max(now, prev_max + 1)`) so Cargo
#     always recompiles affected crates even when git checkout gave an older mtime.
#   - Deleted files -> pruned from the manifest automatically.
set -eu

exec python3 - "$@" <<'PY'
import hashlib
import json
import os
import sys
import time


def die(msg: str) -> None:
    sys.stderr.write(f"touch-changed: {msg}\n")
    sys.exit(2)


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while True:
            chunk = f.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def collect_files(roots: list[str]) -> list[str]:
    found: set[str] = set()
    for root in roots:
        if not os.path.exists(root):
            continue
        if os.path.islink(root):
            continue
        if os.path.isfile(root):
            found.add(os.path.normpath(root))
        elif os.path.isdir(root):
            for dirpath, dirnames, filenames in os.walk(root):
                dirnames.sort()
                for name in sorted(filenames):
                    full = os.path.join(dirpath, name)
                    if not os.path.islink(full) and os.path.isfile(full):
                        found.add(os.path.normpath(full))
    return sorted(found)


def load_manifest(path: str) -> tuple[int, dict[str, tuple[str, int]]]:
    if not os.path.isfile(path):
        return 0, {}
    try:
        with open(path, "r", encoding="utf-8") as f:
            data = json.load(f)
        raw_files = data.get("files", {})
        files: dict[str, tuple[str, int]] = {}
        max_ts = int(data.get("max_ts", 0))
        for k, v in raw_files.items():
            if isinstance(k, str) and isinstance(v, list) and len(v) == 2:
                digest, ts = str(v[0]), int(v[1])
                files[k] = (digest, ts)
                if ts > max_ts:
                    max_ts = ts
        return max_ts, files
    except Exception:
        return 0, {}


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        die("usage: touch-changed.sh <manifest> <path> [<path> ...]")

    manifest_path = argv[0]
    roots = argv[1:]

    prev_max_ts, prev_files = load_manifest(manifest_path)
    now = int(time.time())
    bump_ts = max(now, prev_max_ts + 1)

    paths = collect_files(roots)
    new_files: dict[str, list[object]] = {}
    changed = 0
    unchanged = 0
    new_max_ts = 0

    for path in paths:
        digest = sha256_file(path)
        prev = prev_files.get(path)
        if prev is not None and prev[0] == digest:
            ts = prev[1]
            os.utime(path, (ts, ts))
            new_files[path] = [digest, ts]
            unchanged += 1
        else:
            ts = bump_ts
            os.utime(path, (ts, ts))
            new_files[path] = [digest, ts]
            changed += 1
        if ts > new_max_ts:
            new_max_ts = ts

    if new_max_ts == 0:
        new_max_ts = now

    pruned = len(set(prev_files.keys()) - set(new_files.keys()))

    parent = os.path.dirname(os.path.abspath(manifest_path))
    os.makedirs(parent, exist_ok=True)
    tmp_path = f"{manifest_path}.tmp.{os.getpid()}"
    with open(tmp_path, "w", encoding="utf-8") as f:
        json.dump({"max_ts": new_max_ts, "files": new_files}, f, sort_keys=True)
        f.write("\n")
    os.replace(tmp_path, manifest_path)

    print(
        f"touch-changed: {len(paths)} files "
        f"({changed} changed/new, {unchanged} unchanged, {pruned} pruned)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
PY
