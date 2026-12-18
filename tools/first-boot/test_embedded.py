"""Synthetic storage records. Never opens a machine's container store."""

import base64
import json
import tempfile
import unittest
from pathlib import Path

from embedded import TAG, TAR, digest, inspect_store, verify


def encode(obj):
    return json.dumps(obj).encode()


class Embedded(unittest.TestCase):
    def setUp(self):
        private = tempfile.TemporaryDirectory()
        self.addCleanup(private.cleanup)
        self.store = Path(private.name)
        self.images = self.store / "overlay-images"
        self.layers = self.store / "overlay-layers" / "layers.json"
        self.layers.parent.mkdir()
        first, last = digest(b"base"), digest(b"release")
        config = encode({"rootfs": {"diff_ids": [first, last]}})
        self.config = digest(config)
        self.image = self.images / self.config[7:]
        self.image.mkdir(parents=True)
        self.records = [
            {"id": "a", "diff-digest": first, "diff-size": 4},
            {"id": "b", "parent": "a", "diff-digest": last, "diff-size": 7},
        ]
        self.layers.write_bytes(encode(self.records))
        self.manifest = {
            "config": {"digest": self.config, "size": len(config)},
            "layers": [
                {"mediaType": TAR, "digest": first, "size": 4},
                {"mediaType": TAR + "+gzip", "digest": digest(b"gzip"), "size": 5},
            ],
        }
        source = encode(self.manifest)
        self.expected = digest(source)
        self.row = {
            "id": self.image.name,
            "names": [TAG],
            "digest": self.expected,
            "layer": "b",
            "big-data-digests": {},
        }
        self.blob(self.config, config)
        self.original = self.blob("manifest-" + self.expected, source)
        self.manifest["layers"][-1] = {"mediaType": TAR, "digest": last, "size": 7}
        self.save_local()

    def blob(self, key, data):
        path = self.image / ("=" + base64.b64encode(key.encode()).decode())
        path.write_bytes(data)
        self.row["big-data-digests"][key] = digest(data)
        return path

    def save_local(self):
        local = encode(self.manifest)
        self.local = digest(local)
        (self.image / "manifest").write_bytes(local)
        self.blob("manifest-" + self.local, local)
        self.row["big-data-digests"]["manifest"] = self.local
        (self.images / "images.json").write_bytes(encode([self.row]))

    def test_source_is_not_the_default_manifest(self):
        self.assertNotEqual(self.local, self.expected)
        self.assertEqual(verify(self.store, self.expected), (self.local, self.config))
        with self.assertRaises(ValueError):
            verify(self.store, self.local)

    def test_measure_uncompressed_peak_not_gzip_or_sum(self):
        result = inspect_store(self.store, self.expected)
        self.assertEqual(result.largest_tar_bytes, 7)
        self.assertEqual((result.local, result.config), (self.local, self.config))

    def test_largest_layer_need_not_be_last(self):
        self.manifest["layers"][-1]["size"] = 3
        self.records[-1]["diff-size"] = 3
        self.save_local()
        self.layers.write_bytes(encode(self.records))
        self.assertEqual(inspect_store(self.store, self.expected).largest_tar_bytes, 4)

    def test_invalid_local_sizes_even_when_equal(self):
        for size, stored in ((7, 6), (-1, -1), (True, 1), (1, True), (7.0, 7)):
            with self.subTest(size=size, stored=stored):
                self.manifest["layers"][-1]["size"] = size
                self.records[-1]["diff-size"] = stored
                self.save_local()
                self.layers.write_bytes(encode(self.records))
                with self.assertRaisesRegex(ValueError, "wrong layer size"):
                    inspect_store(self.store, self.expected)

    def test_tag_and_row_are_not_evidence(self):
        self.original.write_bytes(b"tampered")
        with self.assertRaises(ValueError):
            verify(self.store, self.expected)

    def test_wrong_name(self):
        self.row["names"] = ["localhost/other:latest"]
        self.save_local()
        with self.assertRaises(ValueError):
            verify(self.store, self.expected)

    def test_rehashed_local_manifest_cannot_change_content(self):
        self.manifest["layers"][-1]["digest"] = digest(b"wrong")
        self.save_local()
        with self.assertRaises(ValueError):
            verify(self.store, self.expected)

    def test_rehashed_local_manifest_cannot_change_config(self):
        self.manifest["config"]["digest"] = digest(b"other")
        self.save_local()
        with self.assertRaises(ValueError):
            verify(self.store, self.expected)

    def test_configuration_bytes_are_checked(self):
        self.blob(self.config, b"not a configuration")
        with self.assertRaisesRegex(ValueError, "blob mismatch"):
            verify(self.store, self.expected)

    def test_extra_parent(self):
        self.records[0]["parent"] = "b"
        self.layers.write_bytes(encode(self.records))
        with self.assertRaises(ValueError):
            verify(self.store, self.expected)
