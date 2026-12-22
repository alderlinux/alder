"""Synthetic bytes and a fake bucket. No network, no SDK, no credentials."""

import contextlib
import hashlib
import io
import json
import tempfile
import unittest
import urllib.error
from pathlib import Path
from unittest.mock import patch

import release as r

SHORT = '0123456789ab'
NAME = f'alder-testing-{SHORT}-x86_64.iso'
SECRETS = {
    'R2_ACCOUNT_ID': 'a' * 32,
    'R2_RELEASE_ACCESS_KEY_ID': 'b' * 32,
    'R2_RELEASE_SECRET_ACCESS_KEY': 'c' * 64,
    'CLOUDFLARE_PURGE_TOKEN': 'T' * 40,
    'CLOUDFLARE_ZONE_ID': 'd' * 32,
}


class Missing(Exception):
    response = {'ResponseMetadata': {'HTTPStatusCode': 404}}


class Denied(Exception):
    response = {'ResponseMetadata': {'HTTPStatusCode': 403}}


class FakeBucket:
    """Just enough S3: objects, multipart, conditional writes."""

    def __init__(self):
        self.objects, self.uploads, self.log, self.fault = {}, {}, [], None

    def head_object(self, Bucket, Key):
        assert Bucket == r.BUCKET
        if self.fault == 'forbidden':
            raise Denied()
        if Key not in self.objects:
            raise Missing()
        return {'ContentLength': len(self.objects[Key]), 'ETag': '"e-' + Key + '"'}

    def put_object(self, Bucket, Key, Body, IfNoneMatch, **kw):
        assert IfNoneMatch == '*' and Key.startswith('iso/')
        assert 'immutable' in kw['CacheControl']
        self.objects[Key] = Body if self.fault != 'truncate' else Body[:-1]
        self.log.append(('put', Key))

    def create_multipart_upload(self, Bucket, Key, **kw):
        self.uploads['u'] = []
        self.log.append(('create', Key))
        return {'UploadId': 'u'}

    def upload_part(self, Bucket, Key, UploadId, PartNumber, Body):
        assert PartNumber == len(self.uploads[UploadId]) + 1
        if self.fault == 'part':
            raise Denied()
        self.uploads[UploadId].append(Body)
        return {'ETag': f'"p{PartNumber}"'}

    def complete_multipart_upload(self, Bucket, Key, UploadId, MultipartUpload, IfNoneMatch):
        assert IfNoneMatch == '*' and Key not in self.objects
        data = b''.join(self.uploads.pop(UploadId))
        assert len(MultipartUpload['Parts']) > 1
        self.objects[Key] = data if self.fault != 'corrupt' else bytes([data[0] ^ 1]) + data[1:]

    def abort_multipart_upload(self, Bucket, Key, UploadId):
        self.uploads.pop(UploadId, None)
        self.log.append(('abort', Key))

    def get_object(self, Bucket, Key):
        return {'Body': io.BytesIO(self.objects[Key])}

    def delete_object(self, Bucket, Key, IfMatch=None):
        assert IfMatch == '"e-' + Key + '"'
        del self.objects[Key]
        self.log.append(('delete', Key))


def make_candidate(root, content=b'synthetic ISO bytes', **changes):
    root = Path(root)
    sha = hashlib.sha256(content).hexdigest()
    (root / NAME).write_bytes(content)
    manifest = {'schema': 1, 'name': NAME, 'version': f'testing-{SHORT}', 'architecture': 'x86_64',
                'size': len(content), 'sha256': sha,
                'payload': {'commit': SHORT + 'f' * 28}, 'signature': {'identity': r.SIGNER}}
    manifest.update(changes)
    (root / 'manifest.json').write_text(json.dumps(manifest))
    (root / 'SHA256SUMS').write_text(f'{sha}  {NAME}\n')
    for name in ('SHA256SUMS.sigstore.json', 'manifest.json.sigstore.json'):
        (root / name).write_text('{}')
    return sha


class Candidates(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_a_consistent_set_loads(self):
        sha = make_candidate(self.root)
        cand = r.load(self.root)
        self.assertEqual((cand.name, cand.sha256, cand.prefix), (NAME, sha, f'iso/testing-{SHORT}/'))
        self.assertEqual(cand.keys()[0], cand.prefix + NAME)

    def test_refuses_what_does_not_agree(self):
        bad = {
            'corrupted bytes': lambda: (self.root / NAME).write_bytes(b'synthetic ISO byteX'),
            'wrong size': lambda: make_candidate(self.root, size=3),
            'wrong hash': lambda: make_candidate(self.root, sha256='0' * 64),
            'other signer': lambda: make_candidate(self.root, signature={'identity': 'https://x/y@refs/heads/z'}),
            'other name': lambda: make_candidate(self.root, name='latest.iso'),
            'other version': lambda: make_candidate(self.root, version='testing-ffffffffffff'),
            'other commit': lambda: make_candidate(self.root, payload={'commit': 'f' * 40}),
            'missing signature': lambda: (self.root / 'manifest.json.sigstore.json').unlink(),
            'sums for another file': lambda: (self.root / 'SHA256SUMS').write_text(f'{"0" * 64}  {NAME}\n'),
            'extra sums line': lambda: (self.root / 'SHA256SUMS').write_text(
                (self.root / 'SHA256SUMS').read_text() * 2),
        }
        for label, damage in bad.items():
            with self.subTest(label):
                make_candidate(self.root)
                damage()
                with self.assertRaises(r.Failure):
                    r.load(self.root)

    def test_approval_is_for_the_exact_bytes_and_latest_line_wins(self):
        sha = 'a' * 64
        member = lambda body, at: {'author_association': 'MEMBER', 'body': body, 'created_at': at}
        self.assertFalse(r.approval([], sha))
        self.assertTrue(r.approval([member(f'Release approved: sha256:{sha}', '1')], sha))
        self.assertFalse(r.approval([member('Release approved: sha256:' + 'b' * 64, '1')], sha))
        self.assertFalse(r.approval([member(f'Release approved: {sha}', '1'),
                                     member(f'Release approval withdrawn: {sha}', '2')], sha))
        self.assertTrue(r.approval([member(f'Release approval withdrawn: {sha}', '1'),
                                    member(f'Release approved: {sha}', '2')], sha))
        outsider = {'author_association': 'NONE', 'body': f'Release approved: {sha}', 'created_at': '1'}
        self.assertFalse(r.approval([outsider], sha))
        private = {'author_association': 'CONTRIBUTOR', 'user': {'login': 'owner'},
                   'body': f'Release approved: {sha}', 'created_at': '1'}
        self.assertFalse(r.approval([private], sha))
        self.assertTrue(r.approval([private], sha, ('owner',)))
        self.assertFalse(r.approval([private], sha, ('someone-else',)))
        self.assertFalse(r.approval([member(f'we should say Release approved: {sha} soon', '1')], sha))

    def test_credentials_must_all_be_present_and_well_formed(self):
        self.assertEqual(r.credentials(SECRETS, purge=True).keys(), SECRETS.keys())
        with self.assertRaises(r.Failure) as raised:
            r.credentials({k: v for k, v in SECRETS.items() if k != 'R2_ACCOUNT_ID'})
        self.assertIn('R2_ACCOUNT_ID', str(raised.exception))
        with self.assertRaises(r.Failure) as raised:
            r.credentials(dict(SECRETS, R2_RELEASE_SECRET_ACCESS_KEY='short'))
        self.assertNotIn('short', str(raised.exception))
        with self.assertRaises(r.Failure):
            r.credentials({k: v for k, v in SECRETS.items() if k != 'CLOUDFLARE_PURGE_TOKEN'}, purge=True)


class Uploads(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.s3 = FakeBucket()
        self.enterContext(patch.object(r, 'PART', 8))
        self.sha = make_candidate(self.root, b'0123456789abcdefghij')  # three parts
        self.cand = r.load(self.root)

    def test_uploads_the_set_in_order_and_reads_it_back(self):
        urls = r.upload(self.s3, self.cand)
        self.assertEqual(len(urls), 5)
        self.assertTrue(urls[0].startswith('https://download.alderlinux.dev/iso/testing-'))
        self.assertEqual(self.s3.objects[self.cand.keys()[0]], b'0123456789abcdefghij')
        self.assertEqual([k for op, k in self.s3.log if op in ('create', 'put')], self.cand.keys())
        self.assertEqual(self.s3.log[0][0], 'create')

    def test_refuses_to_overwrite_even_one_object(self):
        self.s3.objects[self.cand.keys()[3]] = b'someone else'
        with self.assertRaises(r.Failure):
            r.upload(self.s3, self.cand)
        self.assertEqual(self.s3.log, [])

    def test_a_denied_preflight_is_not_taken_for_absence(self):
        self.s3.fault = 'forbidden'
        with self.assertRaises(r.Failure):
            r.upload(self.s3, self.cand)
        self.assertEqual(self.s3.log, [])

    def test_failed_part_aborts_the_upload(self):
        self.s3.fault = 'part'
        with self.assertRaises(Denied):
            r.upload(self.s3, self.cand)
        self.assertIn(('abort', self.cand.keys()[0]), self.s3.log)
        self.assertEqual(self.s3.objects, {})

    def test_stored_corruption_is_caught_and_removed(self):
        self.s3.fault = 'corrupt'
        with self.assertRaises(r.Failure):
            r.upload(self.s3, self.cand)
        self.assertEqual(self.s3.objects, {})

    def test_stored_truncation_is_caught(self):
        self.s3.fault = 'truncate'
        with self.assertRaises(r.Failure):
            r.upload(self.s3, self.cand)


class Withdrawals(unittest.TestCase):
    VERSION = f'testing-{SHORT}'

    def setUp(self):
        self.s3 = FakeBucket()
        cand = r.Candidate(f'alder-{self.VERSION}-x86_64.iso', self.VERSION, 0, '', Path('.'))
        self.keys = cand.keys()
        for key in self.keys:
            self.s3.objects[key] = b'x'
        self.requests = []

    def opener(self, status_after_purge):
        def opener(request, timeout):
            self.requests.append((request.method, request.full_url))
            if request.method == 'POST':
                self.assertEqual(request.get_header('Authorization'), 'Bearer ' + SECRETS['CLOUDFLARE_PURGE_TOKEN'])
                self.assertIn(f"/zones/{SECRETS['CLOUDFLARE_ZONE_ID']}/purge_cache", request.full_url)
                self.assertEqual(sorted(json.loads(request.data)['files']),
                                 sorted(r.public_url(k) for k in self.keys))
                return io.BytesIO(b'{"success": true}')
            if status_after_purge == 200:
                response = io.BytesIO(b'')
                response.status = 200
                return response
            raise urllib.error.HTTPError(request.full_url, status_after_purge, 'x', {}, None)
        return opener

    def test_delete_then_purge_then_visitor_check(self):
        r.withdraw(self.s3, self.VERSION, SECRETS, sleep=lambda s: None, opener=self.opener(404))
        self.assertEqual(self.s3.objects, {})
        methods = [m for m, _ in self.requests]
        self.assertEqual(methods[0], 'POST')  # the purge comes after the deletes, before any check
        self.assertEqual(methods.count('HEAD'), 5)

    def test_a_cached_copy_that_survives_fails_the_run(self):
        with self.assertRaises(r.Failure) as raised:
            r.withdraw(self.s3, self.VERSION, SECRETS, sleep=lambda s: None, opener=self.opener(200))
        self.assertIn('200', str(raised.exception))

    def test_withdrawing_what_is_already_gone_still_purges(self):
        self.s3.objects.clear()
        r.withdraw(self.s3, self.VERSION, SECRETS, sleep=lambda s: None, opener=self.opener(404))
        self.assertEqual(self.requests[0][0], 'POST')

    def test_refuses_other_names(self):
        for bad in ['latest', '../x', 'testing-zz', '']:
            with self.assertRaises(r.Failure):
                r.withdraw(self.s3, bad, SECRETS, sleep=lambda s: None, opener=self.opener(404))


class Command(unittest.TestCase):
    def run_main(self, *argv, env=None):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err), \
                patch.dict('os.environ', env or {}, clear=True):
            code = r.main(list(argv))
        return code, out.getvalue(), err.getvalue()

    def test_dry_run_commands_need_no_credentials_and_touch_nothing(self):
        with tempfile.TemporaryDirectory() as root:
            make_candidate(root)
            for command in ('verify', 'plan'):
                code, out, _ = self.run_main(command, root)
                self.assertEqual(code, 0)
            self.assertIn('download.alderlinux.dev', out)
        code, out, _ = self.run_main('withdraw-plan', f'testing-{SHORT}')
        self.assertEqual(code, 0)

    def test_upload_and_withdraw_without_secrets_do_nothing(self):
        with tempfile.TemporaryDirectory() as root:
            make_candidate(root)
            with patch.object(r, 'client') as client:
                code, _, err = self.run_main('upload', root)
                self.assertEqual(code, 1)
                self.assertIn('R2_RELEASE_ACCESS_KEY_ID', err)
                code, _, err = self.run_main('withdraw', f'testing-{SHORT}', env={k: v for k, v in SECRETS.items() if k.startswith('R2')})
                self.assertEqual(code, 1)
                self.assertIn('CLOUDFLARE_PURGE_TOKEN', err)
                client.assert_not_called()

    def test_approval_report_does_not_fail_but_enforcement_does(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'comments.json'
            path.write_text('[[]]')
            self.assertEqual(self.run_main('approval', str(path), 'a' * 64, '--report')[0], 0)
            self.assertEqual(self.run_main('approval', str(path), 'a' * 64)[0], 1)
            path.write_text(json.dumps([[{'author_association': 'MEMBER', 'created_at': '1',
                                          'body': 'Release approved: sha256:' + 'a' * 64}]]))
            self.assertEqual(self.run_main('approval', str(path), 'a' * 64)[0], 0)


if __name__ == '__main__':
    unittest.main()
