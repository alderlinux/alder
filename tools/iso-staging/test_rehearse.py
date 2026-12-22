"""S3 protocol checks, synthetic credentials and a captured transport. No network."""

import contextlib
import hashlib
import io
import json
import os
import stat
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from urllib.parse import parse_qs, urlsplit
from xml.etree import ElementTree

import rehearse as r
from botocore.awsrequest import AWSResponse
from botocore.httpsession import URLLib3Session

SETTINGS = {
    'endpoint_url': 'https://' + 'a' * 32 + '.r2.cloudflarestorage.com',
    'aws_access_key_id': 'b' * 32,
    'aws_secret_access_key': 'c' * 64,
}
TAG = '"opaque-multipart-tag"'


class Raw(io.BytesIO):
    def stream(self):
        yield self.read()


class Transfer(unittest.TestCase):
    def setUp(self):
        self.stored = None
        self.parts = []
        self.calls = []
        self.fault = None
        self.output = self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        self.enterContext(patch.object(URLLib3Session, 'send', self.respond))
        self.s3 = self.enterContext(contextlib.closing(r.client(SETTINGS)))

    def respond(self, request):
        url = urlsplit(request.url)
        self.assertEqual('https://' + url.netloc, SETTINGS['endpoint_url'])
        self.assertRegex(url.path, r'^/alder-iso-staging/rehearsal/[0-9a-f]{32}\.bin$')
        self.assertTrue(request.headers['Authorization'].startswith(b'AWS4-HMAC-SHA256 '))
        query = parse_qs(url.query, keep_blank_values=True)
        verb = request.method
        self.calls.append(verb)

        def response(status, body=b'', **headers):
            headers.setdefault('Content-Length', str(len(body)))
            return AWSResponse(request.url, status, headers, Raw(body))

        if verb == 'HEAD':
            if self.fault == 'forbidden':
                return response(403)
            if self.stored is None:
                return response(404)
            return response(200, ETag=TAG, **{'Content-Length': str(len(self.stored)),
                                             'x-amz-meta-test': self.marker})
        if verb == 'POST' and 'uploads' in query:
            self.marker = request.headers['x-amz-meta-test'].decode()
            return response(200, b'<InitiateMultipartUploadResult><UploadId>new</UploadId>'
                                 b'</InitiateMultipartUploadResult>')
        if verb == 'PUT':
            self.assertEqual(query['partNumber'], [str(len(self.parts) + 1)])
            if self.fault == 'part':
                return response(403)
            data = request.body.read()
            self.assertEqual(request.headers['X-Amz-Content-SHA256'].decode(),
                             hashlib.sha256(data).hexdigest())
            self.parts.append(data)
            return response(200, ETag=f'"part{len(self.parts)}"')
        if verb == 'POST':
            self.assertEqual(request.headers['If-None-Match'], b'*')
            parts = ElementTree.fromstring(request.body).findall('{*}Part')
            self.assertEqual([e.findtext('{*}ETag') for e in parts], ['"part1"', '"part2"'])
            self.stored = b''.join(self.parts)
            return response(200, f'<CompleteMultipartUploadResult><ETag>{TAG}</ETag>'
                                 '</CompleteMultipartUploadResult>'.encode())
        if verb == 'DELETE' and query.get('uploadId') == ['new']:
            self.parts.clear()
            return response(204)
        self.assertEqual(request.headers['If-Match'].decode(), TAG)
        if verb == 'DELETE':
            if self.fault != 'not removed':
                self.stored = None
            return response(204)
        self.assertEqual(verb, 'GET')
        if 'Range' not in request.headers:
            return response(200, self.stored, ETag=TAG)
        start = int(request.headers['Range'][6:-1])
        if start == len(self.stored):
            return response(200 if self.fault == 'invalid range accepted' else 416)
        if self.fault == 'ignored':
            return response(200, self.stored, ETag=TAG)
        if self.fault == 'replaced':
            self.marker = 'someone-else'
        data = self.stored[start:]
        if self.fault == 'corrupt':
            data = bytes([data[0] ^ 1]) + data[1:]
        if self.fault == 'offset':
            start += 1
        end = len(self.stored) - 1
        return response(206, data, ETag=TAG, **{'Content-Range': f'bytes {start}-{end}/{end + 1}'})

    def test_signed_parts_resume_and_withdraw(self):
        r.rehearse(self.s3, r.SMALL)
        self.assertEqual(self.calls, ['HEAD', 'POST', 'PUT', 'PUT', 'POST', 'HEAD', 'GET',
                                      'GET', 'GET', 'HEAD', 'DELETE', 'HEAD'])
        self.assertIsNone(self.stored)
        for secret in SETTINGS.values():
            self.assertNotIn(secret, self.output.getvalue())

    def test_refuse_existing_object_and_forbidden_preflight(self):
        self.stored = b'not ours'
        self.marker = 'someone-else'
        for fault in [None, 'forbidden']:
            self.fault = fault
            with self.assertRaises(r.Failure):
                r.rehearse(self.s3, r.SMALL)
        self.assertEqual(self.calls, ['HEAD', 'HEAD'])

    def test_abort_on_failed_part(self):
        self.fault = 'part'
        with self.assertRaises(r.ClientError):
            r.rehearse(self.s3, r.SMALL)
        self.assertEqual(self.calls, ['HEAD', 'POST', 'PUT', 'DELETE'])

    def test_reject_bad_transfers_and_clean_up(self):
        for fault in ['ignored', 'corrupt', 'offset', 'invalid range accepted']:
            with self.subTest(fault=fault):
                self.fault = fault
                self.parts.clear()
                with self.assertRaises(r.Failure):
                    r.rehearse(self.s3, r.SMALL)
                self.assertIsNone(self.stored)
                self.assertNotIn('PASS', self.output.getvalue())

    def test_never_delete_replacement(self):
        self.fault = 'replaced'
        with self.assertRaisesRegex(r.Failure, 'refusing cleanup'):
            r.rehearse(self.s3, r.SMALL)
        self.assertNotIn('DELETE', self.calls)

    def test_false_cleanup_is_failure(self):
        self.fault = 'not removed'
        with self.assertRaises(r.Failure):
            r.rehearse(self.s3, r.SMALL)
        self.assertNotIn('PASS', self.output.getvalue())

    def test_no_other_destination(self):
        with self.assertRaises(r.Failure):
            self.s3.head_object(Bucket='other-bucket', Key='rehearsal/test')
        self.assertFalse(self.calls)


class LocalInputs(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.folder = self.home / '.config/alderlinux'
        self.folder.mkdir(mode=0o700, parents=True)
        self.path = self.folder / 'r2-staging.json'
        self.path.touch(mode=0o600)
        if os.getuid() == 0:
            self.skipTest('non-root operator required')

    def test_staging_only(self):
        config = dict(SETTINGS, bucket=r.BUCKET)
        self.path.write_text(json.dumps(config))
        self.assertEqual(r.credentials(self.home), SETTINGS)
        for change in [{'bucket': 'other'}, {'endpoint_url': 'https://example.com'},
                       {'endpoint_url': SETTINGS['endpoint_url'] + '/other'}, {'region': 'ignored'}]:
            self.path.write_text(json.dumps(config | change))
            with self.assertRaises(r.Failure):
                r.credentials(self.home)

    def test_privacy(self):
        self.path.chmod(0o644)
        with self.assertRaises(r.Failure):
            r.credentials(self.home)
        self.path.unlink()
        self.path.symlink_to(self.folder)
        with self.assertRaises(r.Failure):
            r.credentials(self.home)
        self.assertTrue(stat.S_ISLNK(self.path.lstat().st_mode))
