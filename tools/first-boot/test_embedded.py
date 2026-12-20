"""Synthetic storage records. Never opens a machine's container store."""

import base64
import copy
import json
import shutil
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

    def reseat(self, config, *, source_config=None, source_size=None, local_config=None,
               local_size=None, last=None):
        """Replace the stored configuration (so the image ID) and rebuild both manifests.

        `source_*` and `local_*` override what the manifests say about the
        configuration; `last` replaces the final layer's diff ID in the records and
        the local manifest only. The source manifest keeps its own final layer.
        """
        old = (self.config, self.manifest["config"]["size"])
        shutil.rmtree(self.image)
        self.config = digest(config)
        self.image = self.images / self.config[7:]
        self.image.mkdir()
        self.row.update({"id": self.image.name, "big-data-digests": {}})
        self.blob(self.config, config)
        source = {
            "config": {"digest": source_config or self.config,
                       "size": len(config) if source_size is None else source_size},
            "layers": [
                {"mediaType": TAR, "digest": self.records[0]["diff-digest"], "size": 4},
                {"mediaType": TAR + "+gzip", "digest": digest(b"gzip"), "size": 5},
            ],
        }
        local = copy.deepcopy(source)
        local["config"] = {"digest": local_config or self.config,
                           "size": len(config) if local_size is None else local_size}
        local["layers"][-1] = {"mediaType": TAR, "digest": self.records[-1]["diff-digest"], "size": 7}
        if last:
            self.records[-1]["diff-digest"] = local["layers"][-1]["digest"] = last
            self.layers.write_bytes(encode(self.records))
        self.expected = digest(encode(source))
        self.row["digest"] = self.expected
        self.blob("manifest-" + self.expected, encode(source))
        self.manifest = local
        self.save_local()
        return old

    def ids(self, *diff_ids):
        return encode({"rootfs": {"diff_ids": list(diff_ids)}})

    def test_reseat_alone_is_accepted(self):
        first, last = (record["diff-digest"] for record in self.records)
        self.reseat(self.ids(first, last))
        self.assertEqual(verify(self.root, self.expected), (self.local, self.config))

    def test_consistent_replacement_of_image_configuration_and_local_manifest(self):
        first, last = (record["diff-digest"] for record in self.records)
        old = self.manifest["config"]
        self.reseat(self.ids(first, digest(b"other")), source_config=old["digest"],
                    source_size=old["size"], last=digest(b"other"))
        self.rejects("non-layer manifest difference")

    def test_release_manifest_must_name_the_image_configuration(self):
        first, last = (record["diff-digest"] for record in self.records)
        stranger = digest(b"stranger")
        self.reseat(self.ids(first, last), source_config=stranger, local_config=stranger)
        self.rejects("wrong configuration$")

    def test_configuration_size_in_the_manifests(self):
        first, last = (record["diff-digest"] for record in self.records)
        config = self.ids(first, last)
        for size in (len(config) - 1, len(config) + 1, 0):
            with self.subTest(size=size):
                self.reseat(config, source_size=size, local_size=size)
                self.rejects("wrong configuration size")

    def test_configuration_diff_ids_must_match_the_layers(self):
        first, last = (record["diff-digest"] for record in self.records)
        self.reseat(self.ids(first, digest(b"other")))
        self.rejects("wrong layer")
        self.reseat(self.ids(digest(b"other"), last))
        self.rejects("wrong layer")

    def test_leading_layers_must_be_the_same_in_both_manifests(self):
        self.manifest["layers"][0]["size"] = 5
        self.records[0]["diff-size"] = 5
        self.save_local()
        self.layers.write_bytes(encode(self.records))
        self.rejects("unexpected layer rewrite")

    def test_storage_record_count_and_identity(self):
        extra = {"id": "c", "diff-digest": digest(b"extra"), "diff-size": 1}
        self.rewrite_layers(lambda records: records.append(extra))
        self.rejects("unexpected storage records")
        self.rewrite_layers(lambda records: records.pop())
        self.rewrite_layers(lambda records: records.pop())
        self.rejects("unexpected storage records")

    def test_duplicate_storage_record_ids(self):
        # Two records, one identity: the count matches, the identities do not.
        record = {"id": "a", "parent": "a", "diff-digest": self.records[1]["diff-digest"],
                  "diff-size": 7}
        self.layers.write_bytes(encode([record, dict(record)]))
        self.row["layer"] = "a"
        self.save_row()
        self.rejects("unexpected storage records")
        # A repeated identical record leaves the identities right and the count wrong.
        self.row["layer"] = "b"
        self.save_row()
        self.layers.write_bytes(encode([*self.records, dict(self.records[1])]))
        self.rejects("unexpected storage records")

    def test_source_and_local_manifests_need_the_configuration_layer_count(self):
        source = json.loads(self.original.read_bytes())
        source["layers"].append(source["layers"][0])
        data = encode(source)
        self.expected = digest(data)
        self.row["digest"] = self.expected
        self.blob("manifest-" + self.expected, data)
        self.save_local()
        self.rejects("layer count")

    def test_final_source_layer_must_be_the_gzip_descriptor(self):
        for media in (TAR, "application/vnd.oci.image.layer.v1.tar+zstd", ""):
            with self.subTest(media=media):
                source = json.loads(self.original.read_bytes())
                source["layers"][-1]["mediaType"] = media
                data = encode(source)
                self.expected = digest(data)
                self.row["digest"] = self.expected
                self.blob("manifest-" + self.expected, data)
                self.save_local()
                self.rejects("unexpected source format")

    def test_digest_keyed_copy_of_the_local_manifest(self):
        keyed = self.image / ("=" + base64.b64encode(("manifest-" + self.local).encode()).decode())
        keyed.unlink()
        self.rejects("missing store file")
        keyed.write_bytes(b"{}")
        self.rejects("blob mismatch")
        self.row["big-data-digests"]["manifest-" + self.local] = digest(b"{}")
        self.save_row()
        self.rejects("blob mismatch")

    def save_row(self):
        (self.images / "images.json").write_bytes(encode([self.row]))

    def test_image_row_must_carry_the_expected_digest(self):
        self.row["digest"] = digest(b"another release")
        self.save_row()
        self.rejects("wrong payload")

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

    def vendor_store(self, files=("images.lock", "layers.lock")):
        """Fedora 45's layout: the rootful vendor drop-in and an empty vendor store."""
        dropin = self.root / "usr/share/containers/storage.rootful.conf.d"
        dropin.mkdir(parents=True, exist_ok=True)
        (dropin / "00-vendor-rootful.conf").write_text(
            '[storage.options]\nadditionalimagestores = ["/usr/lib/containers/storage"]\n'
            '[storage.options.overlay]\nmountopt = "nodev,metacopy=on"\n'
        )
        store = self.root / "usr/lib/containers/storage"
        store.mkdir(parents=True, exist_ok=True)
        for name in files:
            (store / name).write_bytes(b"")
        return store

    def test_fedora_45_empty_vendor_store_is_accepted(self):
        self.vendor_store()
        self.assertEqual(verify(self.root, self.expected), (self.local, self.config))
        self.vendor_store(files=())  # an empty directory is also empty

    def test_vendor_store_must_be_provably_empty(self):
        store = self.vendor_store()
        (store / "overlay-images").mkdir()
        self.rejects("additional store")
        (store / "overlay-images").rmdir()
        (store / "images.json").write_text("[]")
        self.rejects("additional store")
        (store / "images.json").unlink()
        (store / "extra.lock").write_text("")
        self.rejects("additional store")
        (store / "extra.lock").unlink()
        (store / "layers.lock").unlink()
        (store / "layers.lock").symlink_to(self.root / "elsewhere")
        self.rejects("additional store")
        (store / "layers.lock").unlink()
        self.assertEqual(verify(self.root, self.expected), (self.local, self.config))

    def test_vendor_store_path_must_be_exact_and_unambiguous(self):
        store = self.vendor_store()
        dropin = self.root / "usr/share/containers/storage.rootful.conf.d/00-vendor-rootful.conf"
        cases = {
            "other path": '["/usr/lib/containers/storage2"]',
            "trailing slash": '["/usr/lib/containers/storage/"]',
            "two stores": '["/usr/lib/containers/storage", "/usr/lib/other"]',
            "twice": '["/usr/lib/containers/storage", "/usr/lib/containers/storage"]',
            "a string": '"/usr/lib/containers/storage"',
        }
        for name, value in cases.items():
            with self.subTest(name):
                dropin.write_text(
                    f"[storage.options]\nadditionalimagestores = {value}\n"
                )
                self.rejects("additional store")
        dropin.write_text(
            '[storage.options]\nadditionalimagestores = ["/usr/lib/containers/storage"]\n'
        )
        # The layer-store variant is never accepted, even with the empty vendor path.
        dropin.write_text(
            '[storage.options]\nadditionallayerstores = ["/usr/lib/containers/storage"]\n'
        )
        self.rejects("additional store")
        dropin.write_text(
            '[storage.options]\nadditionalimagestores = ["/usr/lib/containers/storage"]\n'
        )
        # Missing, a symlink, or the graph root itself are ambiguous.
        store.rename(self.root / "moved")
        self.rejects("missing")
        store.symlink_to(self.root / "moved")
        self.rejects("symlink")
        store.unlink()
        (self.root / "moved").rename(store)
        self.conf.write_text(
            self.conf_text(storage_extra='graphroot = "/usr/lib/containers/storage"\n')
        )
        self.rejects("additional store")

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
