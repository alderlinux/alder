"""Manual observations are not inferred from emulator success."""

import contextlib
import io
import os
import pty
import subprocess
import sys
import time
import unittest
from dataclasses import replace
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
