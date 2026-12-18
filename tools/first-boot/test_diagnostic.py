"""Synthetic inputs only; never read the host's installer logs or touch a VT."""

import contextlib
import io
import os
import stat
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from diagnostic import observer

HERE = Path(__file__).parent
LOGGER = b'anaconda.modules.payloads.payload.rpm_ostree.installation:'
DEBUG = b'DEBUG:' + LOGGER
OUTPUT = DEBUG + b'bootc output: '
DONE = b'INFO:' + LOGGER + b'Bootc deploy complete'
COMMAND = DEBUG + b'Executing bootc install command'
INIT = b'DEBUG:anaconda.modules.common:The configuration is loaded from: private'


class Diagnostic(unittest.TestCase):
    def test_fixed_categories_without_reproducing_input(self):
        line = OUTPUT + b'Error: GetBlob write /var/tmp/private: No space left on device'
        self.assertEqual(observer.classify(line), {
            'OUTPUT', 'ERROR', 'GET_BLOB', 'VAR_TMP_PATH', 'NO_SPACE',
            'VAR_TMP_PATH_AND_NO_SPACE_SAME_LINE',
        })
        for message, expected in [
            (b'layers needed: 67', 'LAYERS'),
            (b'cannot allocate memory', 'ALLOC_FAILED'),
            (b'write (os error 28)', 'NO_SPACE'),
        ]:
            self.assertEqual(observer.classify(OUTPUT + message), {'OUTPUT', expected})
        for message in [b'invalid \xff\x1b[2J', b'os error 280', b'unknown']:
            self.assertEqual(observer.classify(OUTPUT + message), {'OUTPUT'})

    def test_exact_record_boundaries(self):
        self.assertEqual(observer.classify(INIT), {'MODULE_INIT'})
        self.assertEqual(observer.classify(DEBUG + b'Run the bootc based installation'),
                         {'DEPLOY_STARTED'})
        self.assertEqual(observer.classify(COMMAND), {'COMMAND_STAGE'})
        self.assertEqual(observer.classify(DONE), {'DEPLOY_RETURNED'})
        for line in [b'not ' + DONE, DONE + b'?', b'ERROR:' + OUTPUT, b'bootc output: os error 28',
                     b'DEBUG:other:bootc output: out of memory', b'INFO:' + LOGGER + b'bootc output: error:']:
            self.assertEqual(observer.classify(line), set())

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / 'synthetic'
        self.path.touch(mode=0o600)
        self.enterContext(patch.object(observer, 'LOG', self.path))
        self.space = self.enterContext(patch('os.statvfs', return_value=SimpleNamespace(
            f_bavail=1, f_frsize=4096)))

    def test_split_private_text_duplicate_output_and_limits(self):
        data = b'\n'.join([OUTPUT + b'/var/tmp/synthetic-secret', OUTPUT + b'os error 28'] * 2) + b'\n'
        self.path.write_bytes(data)
        stream = self.path.open('rb')
        read = stream.read
        out = io.StringIO()
        with (
            patch.object(observer, 'open_log', return_value=stream),
            patch.object(stream, 'read', side_effect=lambda n: read(min(n, 7))),
            patch.object(observer, 'LIMIT', len(data)),
            contextlib.redirect_stdout(out),
        ):
            observer.main()
        self.assertEqual(out.getvalue().splitlines(), [
            'OBSERVER_STARTED', 'LOG_OPEN', 'OUTPUT', 'VAR_TMP_PATH', 'NO_SPACE', 'LOG_LIMIT',
        ])
        self.space.assert_not_called()

    def test_readiness_and_low_space_after_command_only(self):
        self.path.write_bytes(INIT + b'\n')
        append = iter([COMMAND, DONE])

        def more(_):
            with self.path.open('ab') as f:
                f.write(next(append) + b'\n')

        with self.path.open('rb') as stream:
            self.assertEqual(list(observer.observe(stream, float('inf'), more)), [
                'LOG_OPEN', 'MODULE_INIT', 'COMMAND_STAGE',
                'VAR_TMP_BELOW_64_MIB_AFTER_COMMAND_MARKER', 'DEPLOY_RETURNED',
            ])
        self.space.assert_called_once_with('/var/tmp')

    def test_incomplete_or_overlong_line_is_not_evidence(self):
        for data, end in [(OUTPUT + b'os error 28', 'LOG_LIMIT'),
                          (b'x' * (observer.LINE + 1), 'LINE_LIMIT')]:
            self.path.write_bytes(data)
            with self.path.open('rb') as stream, patch.object(observer, 'LIMIT', len(data)):
                self.assertEqual(list(observer.observe(stream, float('inf'))), ['LOG_OPEN', end])

    def test_stop_on_timeout_truncation_or_replacement(self):
        self.path.write_bytes(b'x')
        with self.path.open('rb') as stream:
            self.assertEqual(list(observer.observe(stream, -1)), ['LOG_OPEN', 'TIME_LIMIT'])
            stream.read()
            self.path.write_bytes(b'')
            self.assertEqual(list(observer.observe(stream, float('inf'))), ['LOG_OPEN', 'LOG_TRUNCATED'])
            self.path.unlink()
            self.path.touch()
            self.assertEqual(list(observer.observe(stream, float('inf'))), ['LOG_OPEN', 'LOG_REPLACED'])

    def test_refuse_non_regular_and_unsafe_files_before_read(self):
        link = self.path.with_suffix('.link')
        link.symlink_to(self.path)
        pipe = self.path.with_suffix('.fifo')
        os.mkfifo(pipe)
        self.path.chmod(0o666)
        for source in (link, pipe, self.path, self.path.parent):
            with (patch.object(observer, 'LOG', source), patch('builtins.open') as read,
                  self.assertRaises(PermissionError)):
                observer.open_log()
            read.assert_not_called()

    def test_private_mode_and_owner(self):
        for uid, mode, links in [(0, 0o644, 1), (1, 0o600, 1), (0, 0o600, 2), (0, 0o600, 1)]:
            info = SimpleNamespace(st_mode=stat.S_IFREG | mode, st_uid=uid, st_nlink=links)
            with patch('os.fstat', return_value=info):
                if uid == 0 and mode == 0o600 and links == 1:
                    with observer.open_log() as stream:
                        self.assertEqual(stream.read(), b'')
                else:
                    with self.assertRaises(PermissionError):
                        observer.open_log()

    def test_no_redirect_to_a_shell_or_installed_payload(self):
        diagnostic = HERE / 'diagnostic'
        recipe = (diagnostic / 'Containerfile').read_text()
        self.assertEqual([s for s in recipe.splitlines() if s.startswith(('FROM', 'ADD', 'COPY'))], [
            'FROM localhost/alder-runtime:probe',
            'COPY observer.py /usr/libexec/alder-private-observer.py',
            'COPY alder-private-observer.service /usr/lib/systemd/system/alder-private-observer.service',
        ])
        unit = (diagnostic / 'alder-private-observer.service').read_text().splitlines()
        self.assertEqual([s for s in unit if s.startswith(('Exec', 'DeviceAllow'))], [
            'ExecStart=/usr/bin/python3 -IB /usr/libexec/alder-private-observer.py',
            'DeviceAllow=/dev/tty8 w',
        ])
        for setting in ('StandardInput=null', 'StandardOutput=tty', 'StandardError=null',
                        'ConditionKernelCommandLine=inst.noshell', 'ConditionKernelCommandLine=rd.live.image',
                        'TTYPath=/dev/tty8', 'PrivateNetwork=yes', 'ProtectSystem=strict',
                        'CapabilityBoundingSet=', 'RuntimeMaxSec=75min', 'DevicePolicy=closed'):
            self.assertIn(setting, unit)
        for normal in (HERE / 'runtime/Containerfile', HERE.parents[1] / 'image/Containerfile'):
            self.assertNotIn('observer', normal.read_text())
