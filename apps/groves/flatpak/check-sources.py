#!/usr/bin/env python3
"""Check that flatpak/cargo-sources.json lists exactly the crates in Cargo.lock.

The Flatpak build has no network access, so a crate missing from the sources
breaks it, and a stale one hides the problem. Regenerate with
flatpak-cargo-generator.py (flatpak-builder-tools) when this fails.
"""
import json
import re
import sys
import tomllib

lock = tomllib.load(open("Cargo.lock", "rb"))
want = {}
for p in lock["package"]:
    if p.get("source", "").startswith("registry+"):
        want[f"{p['name']}-{p['version']}"] = p["checksum"]

have = {}
for s in json.load(open("flatpak/cargo-sources.json")):
    if s.get("type") == "archive":
        m = re.search(r"/([^/]+)\.crate$", s["url"])
        if m:
            have[m.group(1)] = s["sha256"]

missing = sorted(set(want) - set(have))
extra = sorted(set(have) - set(want))
wrong = sorted(k for k in set(want) & set(have) if want[k] != have[k])
for label, items in (("missing from cargo-sources.json", missing),
                     ("in cargo-sources.json but not Cargo.lock", extra),
                     ("with a different checksum", wrong)):
    if items:
        print(f"{label}: {', '.join(items)}")
if missing or extra or wrong:
    sys.exit(1)
print(f"cargo-sources.json matches Cargo.lock ({len(want)} crates)")
