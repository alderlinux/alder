"""Offline fixtures only. No mounts, containers, elevated privileges or real images."""

import os
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import runtime_delta as delta


class RuntimeDelta(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.stock, self.derived, self.context = (root / name for name in ('stock', 'derived', 'context'))
        self.context.mkdir()
        for path in (delta.SCRIPT, delta.UNIT):
            (self.stock / path.parent).mkdir(parents=True, exist_ok=True)
        (self.stock / 'keep').write_bytes(b'original')
        (self.stock / 'dangling').symlink_to('nowhere')
        shutil.copytree(self.stock, self.derived, symlinks=True)
        (self.derived / delta.WANTS).mkdir()
        (self.derived / delta.WANTS).chmod(0o755)
        (self.derived / delta.LINK).symlink_to('../' + delta.UNIT.name)
        for key, name in ((delta.SCRIPT, 'observer.py'), (delta.UNIT, delta.UNIT.name)):
            (self.context / name).write_text(name)
            (self.derived / key).write_text(name)
            (self.derived / key).chmod(0o644)

    def compare(self):
        return delta.compare(self.stock, self.derived, self.context, owner=(os.getuid(), os.getgid()))

    def test_both_wants_layouts(self):
        count, _ = self.compare()
        (self.stock / delta.WANTS).mkdir()
        (self.stock / delta.WANTS).chmod(0o755)
        self.assertEqual(self.compare()[0], count + 1)

    def test_extra_file_even_under_new_directory(self):
        (self.derived / delta.WANTS / 'other.service').touch()
        with self.assertRaisesRegex(ValueError, 'wants contents'):
            self.compare()

    def test_removal_and_extra_file(self):
        (self.derived / 'extra').touch()
        with self.assertRaisesRegex(ValueError, 'additions'):
            self.compare()
        (self.derived / 'keep').unlink()
        with self.assertRaisesRegex(ValueError, 'removed'):
            self.compare()

    def test_content_even_at_same_size_and_time(self):
        changed = self.derived / 'keep'
        changed.write_bytes(b'altered!')
        shutil.copystat(self.stock / 'keep', changed)
        with self.assertRaisesRegex(ValueError, 'content'):
            self.compare()

    def test_wrong_link_or_script(self):
        link = self.derived / delta.LINK
        link.unlink()
        link.symlink_to('/' + str(delta.UNIT))
        with self.assertRaisesRegex(ValueError, 'wants link'):
            self.compare()
        link.unlink()
        link.symlink_to('../' + delta.UNIT.name)
        (self.derived / delta.SCRIPT).write_bytes(b'other')
        with self.assertRaisesRegex(ValueError, 'new file content'):
            self.compare()

    def test_inherited_mode_and_attributes(self):
        with (
            patch.object(delta, 'attributes', side_effect=lambda p: {'test': b'a'} if p == self.stock else {}),
            self.assertRaisesRegex(ValueError, 'extended attributes'),
        ):
            self.compare()
        (self.derived / 'keep').chmod(0o755)
        with self.assertRaisesRegex(ValueError, 'metadata'):
            self.compare()

    def test_new_mode_and_owner(self):
        with self.assertRaisesRegex(ValueError, 'new owner'):
            delta.compare(self.stock, self.derived, self.context, owner=(os.getuid() + 1, os.getgid()))
        (self.derived / delta.UNIT).chmod(0o664)
        with self.assertRaisesRegex(ValueError, 'new file mode'):
            self.compare()

    def test_redirected_new_directory(self):
        wants = self.derived / delta.WANTS
        wants.rename(self.context / 'outside')
        wants.symlink_to(self.context / 'outside')
        with self.assertRaisesRegex(ValueError, 'wants contents'):
            self.compare()

    def test_hardlink_regrouping(self):
        for root, groups in [(self.stock, ('ab', 'cd')), (self.derived, ('ad', 'bc'))]:
            for a, b in groups:
                (root / a).touch()
                os.utime(root / a, ns=(0, 0))
                os.link(root / a, root / b)
        with self.assertRaisesRegex(ValueError, 'hardlink groups'):
            self.compare()

    def test_distinct_images_same_execution_config_and_one_layer(self):
        stock = {'Id': 'a', 'Digest': 'b', 'Architecture': 'amd64', 'Os': 'linux',
                 'Config': {'Cmd': ['init']}, 'RootFS': {'Layers': ['first']}}
        derived = stock | {'Id': 'c', 'Digest': 'd', 'RootFS': {'Layers': ['first', 'addition']}}
        delta.check_images(stock, derived)
        for change in (stock, {'Id': ''}, {'Digest': None}, {'Architecture': 'different'},
                       {'RootFS': {'Layers': ['first', None]}}, {'RootFS': {'Layers': ['other', 'addition']}},
                       {'RootFS': {'Layers': ['first', 'one', 'two']}}, {'Config': {'Cmd': ['other']}}):
            with self.assertRaises(ValueError):
                delta.check_images(stock, derived | change)
