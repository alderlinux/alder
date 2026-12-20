"""Manual observations are not inferred from emulator success."""

import contextlib
import io
import os
import pty
import subprocess
import sys
import tempfile
import time
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

import drives
import review

HERE = os.path.dirname(os.path.abspath(__file__))


class Review(unittest.TestCase):
    def setUp(self):
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))

    def test_profile_includes_both_capacities_and_assigned_identities(self):
        record = review.receipt(b'fixture', review.Guest.KVM32, scsi=True)
        for name in ('TARGET', 'OTHER'):
            disk = getattr(drives, name)
            for change in ({'gib': 32}, {'wwn': '5000000000000000'},
                           {'serial': 'CHANGED'}, {'address': 2}):
                with patch.object(drives, name, replace(disk, **change)):
                    changed = review.receipt(b'fixture', review.Guest.KVM32, scsi=True)
                    self.assertNotEqual(changed, record)

    def test_not_a_terminal_is_incomplete(self):
        code = ("import review\ntry:\n review.confirm('q?', 'CANCELLED'); print('CONFIRMED')\n"
                "except review.Incomplete: print('INCOMPLETE')")
        run = subprocess.run([sys.executable, '-B', '-c', code], input='CANCELLED\n', text=True,
                             capture_output=True, cwd=HERE, timeout=30)
        self.assertEqual(run.stdout.splitlines()[-1], 'INCOMPLETE')

    def test_not_a_terminal_is_refused_before_any_flush_or_wait(self):
        # Where tcflush and select would both succeed, only isatty stops it.
        with patch('os.isatty', return_value=False), patch('termios.tcflush') as flush, \
                patch('select.select', return_value=([0], [], [])) as wait, \
                patch('os.read', return_value=b'CANCELLED\n'):
            with self.assertRaises(review.Incomplete):
                review.confirm('q?', 'CANCELLED')
        flush.assert_not_called()
        wait.assert_not_called()

    def test_failed_flush_is_incomplete(self):
        with patch('os.isatty', return_value=True), patch('termios.tcflush', side_effect=OSError):
            with self.assertRaises(review.Incomplete):
                review.confirm('q?', 'CANCELLED')

    def test_answers_are_read_only_after_the_question(self):
        for token in ('CANCELLED', 'INSTALLED', 'SIGNED-IN'):
            with self.subTest(token=token, queued='token'):
                self.assertEqual(self.session(token, token + '\n', []), ['INCOMPLETE'])
            with self.subTest(token=token, queued='FAIL'):
                self.assertEqual(self.session(token, 'FAIL\n', []), ['INCOMPLETE'])
            with self.subTest(token=token, answered='after'):
                self.assertEqual(self.session(token, token + '\n', [token + '\n']), ['CONFIRMED'])
            with self.subTest(token=token, queued_and_answered='after'):
                self.assertEqual(self.session(token, 'wrong\n', [token + '\n']), ['CONFIRMED'])
        with self.subTest(answered='FAIL after'):
            self.assertEqual(self.session('CANCELLED', 'CANCELLED\n', ['FAIL\n']), ['FAILED'])

    def test_consecutive_prompts_each_need_their_own_line(self):
        self.assertEqual(self.session('SIGNED-IN', '', ['SIGNED-IN\n', 'SIGNED-IN\n'], prompts=2),
                         ['CONFIRMED', 'CONFIRMED'])
        # A second line typed during the first prompt is queued, not the second answer.
        self.assertEqual(self.session('SIGNED-IN', '', ['SIGNED-IN\nSIGNED-IN\n'], prompts=2),
                         ['CONFIRMED', 'INCOMPLETE'])

    def session(self, token, before, answers, prompts=1):
        """Run confirm in a child on a pseudo-terminal; write `before` while the
        child is busy, then one entry of `answers` after each prompt appears."""
        code = (
            "import sys, time, review\n"
            "review.ANSWER_SECONDS = 1\n"
            "time.sleep(0.3)\n"
            "for _ in range(int(sys.argv[1])):\n"
            " try:\n"
            "  review.confirm('q?', sys.argv[2]); print('RESULT CONFIRMED', flush=True)\n"
            " except review.Incomplete: print('RESULT INCOMPLETE', flush=True)\n"
            " except ValueError: print('RESULT FAILED', flush=True)\n"
            " time.sleep(0.3)\n"
        )
        pid, fd = pty.fork()
        if pid == 0:
            os.chdir(HERE)
            os.execv(sys.executable, [sys.executable, '-B', '-c', code, str(prompts), token])
        out = b''
        sent = 0
        try:
            if before:
                os.write(fd, before.encode())
            while True:
                chunk = os.read(fd, 4096)
                if not chunk:
                    break
                out += chunk
                if out.count(b'to confirm') > sent:
                    if sent < len(answers):
                        time.sleep(0.2)
                        os.write(fd, answers[sent].encode())
                    sent += 1
        except OSError:
            pass
        finally:
            os.close(fd)
            os.waitpid(pid, 0)
        return [line.split()[1] for line in out.decode().splitlines() if line.startswith('RESULT ')]


class Records(unittest.TestCase):
    """Each case fails only because of the one property it breaks."""

    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.root.chmod(0o700)
        self.enterContext(contextlib.chdir(self.root))
        self.good = self.root / 'good'
        self.good.write_bytes(b'record\n')
        self.good.chmod(0o600)

    def test_private_record_is_read(self):
        self.assertEqual(review.read_record(self.good), b'record\n')

    def test_a_link_to_a_correct_private_record_is_refused(self):
        link = self.root / 'symlink'
        link.symlink_to(self.good)
        with self.assertRaisesRegex(ValueError, 'private operator record'):
            review.read_record(link)
        hard = self.root / 'hard'
        os.link(self.good, hard)
        for path in (hard, self.good):
            with self.assertRaisesRegex(ValueError, 'private operator record'):
                review.read_record(path)

    def test_group_or_world_access_is_refused(self):
        for mode in (0o640, 0o604, 0o660, 0o606, 0o700 | 0o010, 0o602):
            with self.subTest(mode=oct(mode)):
                self.good.chmod(mode)
                with self.assertRaisesRegex(ValueError, 'private operator record'):
                    review.read_record(self.good)

    def test_other_owner_and_other_types_are_refused(self):
        with patch('os.getuid', return_value=os.getuid() + 1):
            with self.assertRaisesRegex(ValueError, 'private operator record'):
                review.read_record(self.good)
        folder = self.root / 'folder'
        folder.mkdir(mode=0o700)
        with self.assertRaisesRegex(ValueError, 'private operator record'):
            review.read_record(folder)

    def test_expected_needs_a_private_working_directory(self):
        identity = f'1 {"a" * 64}\n'.encode()
        (self.root / review.EXPECTED).write_bytes(identity)
        (self.root / review.EXPECTED).chmod(0o600)
        self.assertEqual(review.expected(), identity)
        for mode in (0o750, 0o705, 0o770, 0o707):
            with self.subTest(mode=oct(mode)):
                self.root.chmod(mode)
                with self.assertRaisesRegex(ValueError, 'private working directory'):
                    review.expected()
        self.root.chmod(0o700)
        with patch('os.getuid', return_value=os.getuid() + 1):
            with self.assertRaisesRegex(ValueError, 'private working directory'):
                review.expected()
