"""Check the private ISO's containers-storage metadata in a disposable inspector.

Call with the store root on the read-only live filesystem, not the host store.
Only the layout observed in #1002 is supported. Does not verify file contents,
prove what bootc deploys or authenticate a publisher.
"""

import base64
import hashlib
import json
import re
from typing import NamedTuple

TAG = "localhost/alder:private-8198625"
TAR = "application/vnd.oci.image.layer.v1.tar"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return "sha256:" + hashlib.sha256(data).hexdigest()


class Inspection(NamedTuple):
    local: str
    config: str
    largest_tar_bytes: int


def verify(store, expected):
    """Return the local manifest and config digests, never a substitute source."""
    result = inspect_store(store, expected)
    return result.local, result.config


def inspect_store(store, expected):
    """Also report the largest declared uncompressed layer, not a RAM floor."""
    require(re.fullmatch(r"sha256:[0-9a-f]{64}", expected), "invalid source digest")
    images = store / "overlay-images"
    [row] = json.loads((images / "images.json").read_bytes())
    require(row["names"] == [TAG] and row["digest"] == expected, "wrong payload")
    require(re.fullmatch(r"[0-9a-f]{64}", row["id"]), "invalid image ID")
    image = images / row["id"]

    def blob(key, wanted):
        name = "=" + base64.b64encode(key.encode("ascii")).decode("ascii")
        data = (image / name).read_bytes()
        require(digest(data) == wanted == row["big-data-digests"][key], "blob mismatch")
        return data

    source = json.loads(blob("manifest-" + expected, expected))
    default = (image / "manifest").read_bytes()
    local = digest(default)
    require(local == row["big-data-digests"]["manifest"], "wrong local manifest")
    require(default == blob("manifest-" + local, local), "wrong keyed manifest")
    unpacked = json.loads(default)
    original = source.pop("layers")
    layers = unpacked.pop("layers")
    require(source == unpacked, "non-layer manifest difference")
    config = "sha256:" + row["id"]
    require(source["config"]["digest"] == config, "wrong configuration")
    data = blob(config, config)
    require(len(data) == source["config"]["size"], "wrong configuration size")
    ids = json.loads(data)["rootfs"]["diff_ids"]

    # The final gzip descriptor became a tar descriptor in local storage.
    # The source manifest commits to the configuration and hence all diff IDs.
    require(ids and len(ids) == len(original) == len(layers), "layer count")
    require(original[:-1] == layers[:-1], "unexpected layer rewrite")
    require(original[-1]["mediaType"] == TAR + "+gzip", "unexpected source format")
    records = json.loads((store / "overlay-layers" / "layers.json").read_bytes())
    by_id = {item["id"]: item for item in records}
    require(len(ids) == len(records) == len(by_id), "unexpected storage records")
    cursor = row["layer"]
    for diff, layer in zip(reversed(ids), reversed(layers), strict=True):
        record = by_id.pop(cursor)
        require(layer["mediaType"] == TAR, "unexpected local format")
        require(diff == layer["digest"] == record["diff-digest"], "wrong layer")
        size = layer["size"]
        require(
            type(size) is int
            and type(record["diff-size"]) is int
            and size == record["diff-size"]
            and size >= 0,
            "wrong layer size",
        )
        cursor = record.get("parent")
    require(not cursor, "extra parent")
    return Inspection(local, config, max(layer["size"] for layer in layers))
