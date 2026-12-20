"""Manual observations are not inferred from emulator success."""

import contextlib
import io
import unittest
from dataclasses import replace
from unittest.mock import patch

import drives
import review


class Review(unittest.TestCase):
    def setUp(self):
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        self.tty = self.enterContext(patch('sys.stdin'))
        self.select = self.enterContext(patch('select.select'))
        self.select.return_value = ([self.tty], [], [])

    def test_profile_includes_both_capacities_and_assigned_identities(self):
        record = review.receipt(b'fixture', review.Guest.KVM32, scsi=True)
        for name in ('TARGET', 'OTHER'):
            disk = getattr(drives, name)
            for change in ({'gib': 32}, {'wwn': '5000000000000000'},
                           {'serial': 'CHANGED'}, {'address': 2}):
                with patch.object(drives, name, replace(disk, **change)):
                    changed = review.receipt(b'fixture', review.Guest.KVM32, scsi=True)
                    self.assertNotEqual(changed, record)

    def test_only_explicit_stage_confirmation_accepted(self):
        self.tty.readline.return_value = 'CANCELLED\n'
        review.confirm('reviewed?', 'CANCELLED')
        with self.assertRaises(review.Incomplete):
            review.confirm('installed?', 'INSTALLED')
        self.tty.readline.return_value = 'FAIL\n'
        with self.assertRaisesRegex(ValueError, 'operator observed failure'):
            review.confirm('installed?', 'INSTALLED')

    def test_timeout_and_redirect_do_not_read_an_answer(self):
        self.select.return_value = ([], [], [])
        with self.assertRaises(review.Incomplete):
            review.confirm('reviewed?', 'CANCELLED')
        self.select.assert_called_once_with([self.tty], [], [], 300)
        self.tty.isatty.return_value = False
        with self.assertRaises(review.Incomplete):
            review.confirm('reviewed?', 'CANCELLED')
        self.tty.readline.assert_not_called()
