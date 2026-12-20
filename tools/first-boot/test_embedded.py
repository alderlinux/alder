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
        self.root = Path(private.name)
        self.store = self.root / "var/lib/containers/storage"
        conf = self.root / "usr/share/containers"
        conf.mkdir(parents=True)
        # The shape containers-common ships; not an observation of Fedora 45.
        self.conf = conf / "storage.conf"
        self.conf.write_text(
            '[storage]\ndriver = "overlay"\nrunroot = "/run/containers/storage"\n'
            'graphroot = "/var/lib/containers/storage"\n'
            "[storage.options]\nadditionalimagestores = [ ]\n"
        )
        self.images = self.store / "overlay-images"
        self.layers = self.store / "overlay-layers" / "layers.json"
        self.layers.parent.mkdir(parents=True)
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
        self.assertEqual(verify(self.root, self.expected), (self.local, self.config))
        with self.assertRaises(ValueError):
            verify(self.root, self.local)

    def test_measure_uncompressed_peak_not_gzip_or_sum(self):
        result = inspect_store(self.root, self.expected)
        self.assertEqual(result.largest_tar_bytes, 7)
        self.assertEqual((result.local, result.config), (self.local, self.config))

    def test_largest_layer_need_not_be_last(self):
        self.manifest["layers"][-1]["size"] = 3
        self.records[-1]["diff-size"] = 3
        self.save_local()
        self.layers.write_bytes(encode(self.records))
        self.assertEqual(inspect_store(self.root, self.expected).largest_tar_bytes, 4)

    def test_invalid_local_sizes_even_when_equal(self):
        for size, stored in ((7, 6), (-1, -1), (True, 1), (1, True), (7.0, 7)):
            with self.subTest(size=size, stored=stored):
                self.manifest["layers"][-1]["size"] = size
                self.records[-1]["diff-size"] = stored
                self.save_local()
                self.layers.write_bytes(encode(self.records))
                with self.assertRaisesRegex(ValueError, "wrong layer size"):
                    inspect_store(self.root, self.expected)

    def test_tag_and_row_are_not_evidence(self):
        self.original.write_bytes(b"tampered")
        with self.assertRaises(ValueError):
            verify(self.root, self.expected)

    def test_wrong_name(self):
        self.row["names"] = ["localhost/other:latest"]
        self.save_local()
        with self.assertRaises(ValueError):
            verify(self.root, self.expected)

    def test_rehashed_local_manifest_cannot_change_content(self):
        self.manifest["layers"][-1]["digest"] = digest(b"wrong")
        self.save_local()
        with self.assertRaises(ValueError):
            verify(self.root, self.expected)

    def test_rehashed_local_manifest_cannot_change_config(self):
        self.manifest["config"]["digest"] = digest(b"other")
        self.save_local()
        with self.assertRaises(ValueError):
            verify(self.root, self.expected)

    def test_configuration_bytes_are_checked(self):
        self.blob(self.config, b"not a configuration")
        with self.assertRaisesRegex(ValueError, "blob mismatch"):
            verify(self.root, self.expected)

    def test_extra_parent(self):
        self.records[0]["parent"] = "b"
        self.layers.write_bytes(encode(self.records))
        with self.assertRaises(ValueError):
            verify(self.root, self.expected)

    def rewrite_rows(self, edit):
        rows = json.loads((self.images / "images.json").read_bytes())
        edit(rows[0])
        (self.images / "images.json").write_bytes(encode(rows))

    def rewrite_layers(self, edit):
        edit(self.records)
        self.layers.write_bytes(encode(self.records))

    def rejects(self, pattern=""):
        with self.assertRaisesRegex(ValueError, pattern):
            verify(self.root, self.expected)

    def test_duplicate_and_case_variant_keys_in_the_image_row(self):
        raw = (self.images / "images.json").read_bytes().decode()
        for extra in (
            '"names": ["x"]',
            '"Names": ["x"]',
            '"Layer": "a"',
            '"layer": "a"',
        ):
            with self.subTest(extra=extra):
                (self.images / "images.json").write_bytes(
                    raw.replace("{", "{" + extra + ",", 1).encode()
                )
                self.rejects("duplicate key|case-variant")
        (self.images / "images.json").write_bytes(
            raw.replace('"names"', '"Names"').encode()
        )
        self.rejects("case-variant")

    def test_duplicate_and_case_variant_keys_in_layer_records(self):
        raw = self.layers.read_bytes().decode()
        for key in ("diff-digest", "Diff-Digest", "DIFF-DIGEST"):
            with self.subTest(key=key):
                self.layers.write_bytes(
                    raw.replace(
                        '"id": "b"', f'"id": "b", "{key}": "sha256:0"', 1
                    ).encode()
                )
                self.rejects("duplicate key|case-variant")
        self.layers.write_bytes(raw.replace('"diff-digest"', '"Diff-Digest"').encode())
        self.rejects("case-variant")

    def test_duplicate_keys_in_verified_blobs(self):
        manifest = encode(self.manifest).decode()
        self.save_local()
        (self.image / "manifest").write_bytes(
            manifest.replace("{", '{"Layers": [],', 1).encode()
        )
        self.rejects()
        data = json.dumps({"rootfs": {"diff_ids": ["x"], "Diff_Ids": ["y"]}}).encode()
        self.blob(self.config, data)
        self.rejects()

    def test_compressed_digest_naming_another_layer(self):
        first, last = self.records[0]["diff-digest"], self.records[1]["diff-digest"]
        for index, value in ((0, last), (1, first), (1, digest(b"evil"))):
            with self.subTest(index=index):
                self.rewrite_layers(
                    lambda r, i=index, v=value: r[i].update(
                        {"compressed-diff-digest": v}
                    )
                )
                self.rejects("compressed digest")
                self.records[index].pop("compressed-diff-digest")
        self.rewrite_layers(lambda r: r[0].update({"compressed-size": 99}))
        self.rejects("compressed size")

    def test_own_compressed_identity_is_accepted(self):
        self.rewrite_layers(
            lambda r: [
                x.update(
                    {
                        "compressed-diff-digest": x["diff-digest"],
                        "compressed-size": x["diff-size"],
                    }
                )
                for x in r
            ]
        )
        self.assertEqual(verify(self.root, self.expected), (self.local, self.config))

    def test_volatile_layer_records_are_candidates_too(self):
        (self.layers.parent / "volatile-layers.json").write_bytes(b"[]")
        self.rejects("volatile")

    def test_symlinks_in_the_store_path(self):
        outside = self.root / "outside"
        outside.mkdir()
        for relative in (
            "overlay-images",
            "overlay-layers",
            "overlay-images/images.json",
        ):
            with self.subTest(relative=relative):
                link = self.store / relative
                moved = outside / relative.replace("/", "_")
                link.rename(moved)
                link.symlink_to(moved)
                self.rejects("symlink")
                link.unlink()
                moved.rename(link)
        (self.root / "var/lib/containers/storage").rename(self.root / "elsewhere")
        (self.root / "var/lib/containers/storage").symlink_to(self.root / "elsewhere")
        self.rejects("symlink")

    def test_symlinked_blob_and_image_directory(self):
        blob = next(self.image.glob("=*"))
        data = blob.read_bytes()
        blob.unlink()
        (self.root / "copy").write_bytes(data)
        blob.symlink_to(self.root / "copy")
        self.rejects("symlink")

    def conf_text(self, extra="", options="", storage_extra=""):
        return (
            '[storage]\ndriver = "overlay"\n'
            + storage_extra
            + "[storage.options]\n"
            + options
            + extra
        )

    def test_default_configuration_is_accepted_and_reported(self):
        self.assertEqual(
            inspect_store(self.root, self.expected).graphroot,
            "/var/lib/containers/storage",
        )

    def test_graph_root_follows_the_configuration(self):
        moved = self.root / "srv/images"
        moved.parent.mkdir()
        self.store.rename(moved)
        self.rejects()
        self.conf.write_text(
            self.conf_text(storage_extra='graphroot = "/srv/images"\n')
        )
        self.assertEqual(
            inspect_store(self.root, self.expected).graphroot, "/srv/images"
        )

    def test_hostile_storage_configuration(self):
        cases = {
            "additional image store": self.conf_text(
                'additionalimagestores = ["/usr/lib/other"]\n'
            ),
            "additional layer store": self.conf_text(
                'additionallayerstores = ["/x:ref"]\n'
            ),
            "image store": self.conf_text(storage_extra='imagestore = "/srv/images"\n'),
            "image store in options": self.conf_text('imagestore = "/srv/images"\n'),
            "other driver": '[storage]\ndriver = "vfs"\n',
            "no driver": "[storage]\n",
            "empty file": "",
            "driver priority": self.conf_text(
                storage_extra='driver_priority = ["vfs"]\n'
            ),
            "transient": self.conf_text(storage_extra="transient_store = true\n"),
            "graph root variable": self.conf_text(
                storage_extra='graphroot = "$HOME/s"\n'
            ),
            "graph root dot dot": self.conf_text(
                storage_extra='graphroot = "/var/lib/../lib/containers/storage"\n'
            ),
            "graph root relative": self.conf_text(
                storage_extra='graphroot = "var/lib/containers/storage"\n'
            ),
            "graph root trailing slash": self.conf_text(
                storage_extra='graphroot = "/var/lib/containers/storage/"\n'
            ),
            "case-variant key": self.conf_text('AdditionalImageStores = ["/x"]\n'),
            "case-variant table": '[Storage]\ndriver = "overlay"\n',
            "case-variant graph root": self.conf_text(
                storage_extra='GraphRoot = "/srv"\n'
            ),
            "not TOML": "[storage\n",
        }
        for name, text in cases.items():
            with self.subTest(name):
                self.conf.write_text(text)
                self.rejects()

    def test_missing_configuration_is_not_assumed(self):
        self.conf.unlink()
        self.rejects("driver")

    def test_higher_priority_files_replace_or_extend_the_default(self):
        etc = self.root / "etc/containers"
        etc.mkdir(parents=True)
        # The first main file wins outright, so /usr/share's is no longer read.
        (etc / "storage.conf").write_text("[storage]\n")
        self.rejects("driver")
        (etc / "storage.conf").write_text(self.conf_text())
        self.assertEqual(verify(self.root, self.expected), (self.local, self.config))
        for directory in ("storage.conf.d", "storage.rootful.conf.d"):
            with self.subTest(directory):
                dropin = etc / directory
                dropin.mkdir()
                (dropin / "10-extra.conf").write_text(
                    '[storage.options]\nadditionalimagestores = ["/x"]\n'
                )
                self.rejects("additional store")
                (dropin / "10-extra.conf").unlink()
                dropin.rmdir()
        usr = self.root / "usr/share/containers/storage.conf.d"
        usr.mkdir()
        (usr / "10-extra.conf").write_text('[storage]\nimagestore = "/x"\n')
        self.rejects("image store")
        # Same name in /etc replaces it, as the library does.
        (etc / "storage.conf.d").mkdir()
        (etc / "storage.conf.d" / "10-extra.conf").write_text("[storage]\n")
        self.assertEqual(verify(self.root, self.expected), (self.local, self.config))
        (usr / "50-late.conf").write_text(
            '[storage.options]\nadditionallayerstores = ["/x"]\n'
        )
        self.rejects("additional store")
        (usr / "50-late.conf").write_text("not = [valid")
        self.rejects("storage configuration")

    def test_user_configuration_and_symlinked_configuration(self):
        user = self.root / "root/.config/containers"
        user.mkdir(parents=True)
        (user / "storage.conf").write_text(self.conf_text())
        self.rejects("user storage")
        (user / "storage.conf").unlink()
        real = self.root / "real.conf"
        real.write_text(self.conf.read_text())
        self.conf.unlink()
        self.conf.symlink_to(real)
        self.rejects("symlink")

    def test_environment_overrides_named_in_the_live_root(self):
        for tree, text in (
            ("etc/environment", b"STORAGE_OPTS=overlay.imagestore=/x\n"),
            ("etc/profile.d/x.sh", b"export CONTAINERS_STORAGE_CONF=/x\n"),
            ("usr/lib/systemd/system/a.service", b"Environment=STORAGE_DRIVER=vfs\n"),
        ):
            with self.subTest(tree):
                path = self.root / tree
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(text)
                self.rejects("environment")
                path.unlink()
        self.assertEqual(verify(self.root, self.expected), (self.local, self.config))
