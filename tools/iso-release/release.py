"""Hand a CI-built installer ISO to the release bucket, or withdraw it (#1128).

Used only by `.github/workflows/release-iso.yml`, which starts by hand. Inputs are the files
`iso.yml` signed (the signature check is the workflow's: `verify-candidate.sh`); this module binds
them together, refuses anything that does not match, and writes under one immutable prefix of
`alder-iso-releases`, never over an existing object. Credentials come from the environment, only
in the `upload` and `withdraw` commands, and nothing is printed from them.

    release.py verify   DIR                    the files agree: name, size, SHA-256, manifest
    release.py approval COMMENTS SHA256 [--report]   the owner's approval of these bytes is recorded
    release.py plan     DIR                    what an upload would write and where
    release.py upload   DIR                    multipart upload, full re-read, hash check
    release.py withdraw VERSION                delete the objects, purge the cache, check anonymously
"""

import argparse
import hashlib
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request
from contextlib import closing
from pathlib import Path

BUCKET = 'alder-iso-releases'
PUBLIC = 'https://download.alderlinux.dev'
SIGNER = 'https://github.com/alderlinux/alder/.github/workflows/iso.yml@refs/heads/main'
MIB = 1024**2
PART = 64 * MIB  # R2 wants equal parts but the last; 4.5 GB is 70 of them
NAME = re.compile(r'alder-testing-([0-9a-f]{12})-x86_64\.iso')
VERSION = re.compile(r'testing-[0-9a-f]{12}')
SHA = re.compile(r'[0-9a-f]{64}')
SIDECARS = ('SHA256SUMS', 'SHA256SUMS.sigstore.json', 'manifest.json', 'manifest.json.sigstore.json')
# Where the secrets go, and nowhere else (never print these values).
ENV = {
    'R2_ACCOUNT_ID': r'[0-9a-f]{32}',
    'R2_RELEASE_ACCESS_KEY_ID': r'[0-9a-fA-F]{32}',
    'R2_RELEASE_SECRET_ACCESS_KEY': r'[0-9a-fA-F]{64}',
}
PURGE_ENV = {'CLOUDFLARE_PURGE_TOKEN': r'[A-Za-z0-9_-]{20,80}', 'CLOUDFLARE_ZONE_ID': r'[0-9a-f]{32}'}
APPROVED = re.compile(r'^Release approved: (?:sha256:)?([0-9a-f]{64})[ \t]*$', re.M)
REVOKED = re.compile(r'^Release approval withdrawn: (?:sha256:)?([0-9a-f]{64})[ \t]*$', re.M)


class Failure(Exception):
    """A fixed, public message. Never interpolate service errors, headers or credentials."""


def require(ok, message):
    if not ok:
        raise Failure(message)


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, 'rb') as stream:
        while block := stream.read(MIB):
            digest.update(block)
    return digest.hexdigest()


class Candidate:
    def __init__(self, name, version, size, sha256, directory):
        self.name, self.version, self.size, self.sha256, self.directory = name, version, size, sha256, directory

    @property
    def prefix(self):
        return f'iso/{self.version}/'

    def keys(self):
        """ISO first; the files that make the set verifiable go last."""
        return [self.prefix + self.name] + [self.prefix + n for n in SIDECARS]

    def local(self, key):
        return self.directory / key.removeprefix(self.prefix)


def load(directory):
    """The directory a download of `alder-iso` and `alder-iso-verification` leaves, checked."""
    directory = Path(directory)
    manifest_path = directory / 'manifest.json'
    require(manifest_path.is_file() and not manifest_path.is_symlink(), 'no manifest')
    require(manifest_path.stat().st_size < 65536, 'manifest too large')
    manifest = json.loads(manifest_path.read_text())
    require(isinstance(manifest, dict) and manifest.get('schema') == 1, 'unknown manifest schema')
    name = manifest.get('name')
    require(isinstance(name, str) and NAME.fullmatch(name), 'unexpected ISO name')
    short = NAME.fullmatch(name).group(1)
    require(manifest.get('version') == f'testing-{short}' and manifest.get('architecture') == 'x86_64',
            'version or architecture does not match the name')
    require(manifest.get('payload', {}).get('commit', '')[:12] == short, 'name does not match the payload commit')
    require(manifest.get('signature', {}).get('identity') == SIGNER, 'manifest names another signer')
    size, sha = manifest.get('size'), manifest.get('sha256')
    require(isinstance(size, int) and size > 0 and isinstance(sha, str) and SHA.fullmatch(sha),
            'manifest size or SHA-256 invalid')
    for item in (name,) + SIDECARS:
        path = directory / item
        require(path.is_file() and not path.is_symlink(), f'missing file: {item}')
    sums = (directory / 'SHA256SUMS').read_text().splitlines()
    require(sums == [f'{sha}  {name}'], 'SHA256SUMS does not match the manifest')
    iso = directory / name
    require(iso.stat().st_size == size, 'size does not match the manifest')
    require(sha256_file(iso) == sha, 'SHA-256 does not match the manifest')
    return Candidate(name, manifest['version'], size, sha, directory)


def approval(comments, sha256, approvers=()):
    """Is the exact ISO approved on #1120? The latest approval or withdrawal line for these bytes decides.

    `comments` is the issue's comments from the API. Only a member of the organisation counts. This
    A private member looks like a CONTRIBUTOR to the workflow's token, so the logins in `approvers`
    (RELEASE_APPROVERS) count too. This is a record, not a barrier: every agent acts through the owner's account, so the barrier that
    matters is the `release` environment's required reviewer (see tools/iso-release/README.md).
    """
    state = False
    for comment in sorted(comments, key=lambda c: c.get('created_at', '')):
        login = (comment.get('user') or {}).get('login')
        if comment.get('author_association') not in ('OWNER', 'MEMBER') and login not in approvers:
            continue
        body = comment.get('body') or ''
        for pattern, value in ((APPROVED, True), (REVOKED, False)):
            if sha256 in pattern.findall(body):
                state = value
    return state


def public_url(key):
    return f'{PUBLIC}/{key}'


def credentials(environ, purge=False):
    wanted = dict(ENV, **(PURGE_ENV if purge else {}))
    missing = [name for name in wanted if not environ.get(name)]
    require(not missing, 'missing secrets: ' + ', '.join(missing))
    require(all(re.fullmatch(pattern, environ[name]) for name, pattern in wanted.items()),
            'a credential has an unexpected shape')
    return {name: environ[name] for name in wanted}


def client(settings):
    """An S3 client for the release bucket only: no profile, proxy or endpoint from the environment."""
    from botocore.config import Config
    from botocore.session import Session

    endpoint = f"https://{settings['R2_ACCOUNT_ID']}.r2.cloudflarestorage.com"
    session = Session()
    session.set_config_variable('config_file', os.devnull)
    session.set_config_variable('credentials_file', os.devnull)
    opts = Config(signature_version='s3v4', request_checksum_calculation='when_required',
                  s3={'addressing_style': 'path', 'payload_signing_enabled': True},
                  proxies={}, connect_timeout=10, read_timeout=120,
                  ignore_configured_endpoint_urls=True, retries={'total_max_attempts': 3})
    s3 = session.create_client('s3', region_name='auto', config=opts, endpoint_url=endpoint,
                               aws_access_key_id=settings['R2_RELEASE_ACCESS_KEY_ID'],
                               aws_secret_access_key=settings['R2_RELEASE_SECRET_ACCESS_KEY'])

    def check_destination(request, **kwargs):
        require(request.url.startswith(f'{endpoint}/{BUCKET}/iso/'), 'unexpected destination')

    s3.meta.events.register_first('before-send.s3', check_destination)
    return s3


def status(error):
    return getattr(error, 'response', {}).get('ResponseMetadata', {}).get('HTTPStatusCode')


def head(s3, key):
    """The object's metadata, or None if it is absent. Any other answer is a failure."""
    try:
        return s3.head_object(Bucket=BUCKET, Key=key)
    except Exception as error:  # noqa: BLE001 - never print what the service said
        require(status(error) == 404, 'unexpected service status')
        return None


def reread(s3, key, size):
    """SHA-256 of the stored bytes: a multipart ETag is not a checksum."""
    response = s3.get_object(Bucket=BUCKET, Key=key)
    digest, total = hashlib.sha256(), 0
    with closing(response['Body']) as body:
        while block := body.read(MIB):
            total += len(block)
            require(total <= size, 'stored object is larger than the source')
            digest.update(block)
    require(total == size, 'stored object is shorter than the source')
    return digest.hexdigest()


def put_one(s3, key, path, expected_sha):
    """One complete object under a fresh key; the same bytes are read back and hashed."""
    size = path.stat().st_size
    cache = 'public, max-age=31536000, immutable'
    kind = 'application/x-iso9660-image' if key.endswith('.iso') else 'application/octet-stream'
    digest = hashlib.sha256()
    common = {'Bucket': BUCKET, 'Key': key}
    if size <= PART:
        data = path.read_bytes()
        digest.update(data)
        s3.put_object(**common, Body=data, ContentType=kind, CacheControl=cache, IfNoneMatch='*')
    else:
        upload_id = s3.create_multipart_upload(**common, ContentType=kind, CacheControl=cache)['UploadId']
        try:
            parts = []
            with open(path, 'rb') as stream:
                for number in range(1, (size + PART - 1) // PART + 1):
                    block = stream.read(PART)
                    digest.update(block)
                    result = s3.upload_part(**common, UploadId=upload_id, PartNumber=number, Body=block)
                    parts.append({'ETag': result['ETag'], 'PartNumber': number})
            s3.complete_multipart_upload(**common, UploadId=upload_id,
                                         MultipartUpload={'Parts': parts}, IfNoneMatch='*')
        except BaseException:
            # A timeout can hide a commit: the next retry sees the object and refuses to overwrite it.
            s3.abort_multipart_upload(**common, UploadId=upload_id)
            raise
    require(digest.hexdigest() == expected_sha, 'source changed while it was read')
    meta = head(s3, key)
    require(meta is not None and meta['ContentLength'] == size, 'stored size differs')
    if reread(s3, key, size) != expected_sha:
        # Ours (we just created it; nothing else writes here): take it back down.
        s3.delete_object(**common, IfMatch=meta['ETag'])
        raise Failure('stored SHA-256 differs; the object was removed')


def upload(s3, cand):
    keys = cand.keys()
    for key in keys:
        require(head(s3, key) is None, 'refusing to overwrite: an object already exists under this version')
    for key in keys:
        path = cand.local(key)
        put_one(s3, key, path, cand.sha256 if key.endswith('.iso') else sha256_file(path))
        print('stored', key, flush=True)
    return [public_url(k) for k in keys]


def purge(token, zone, urls, opener=urllib.request.urlopen):
    request = urllib.request.Request(
        f'https://api.cloudflare.com/client/v4/zones/{zone}/purge_cache',
        data=json.dumps({'files': urls}).encode(), method='POST',
        headers={'Authorization': f'Bearer {token}', 'Content-Type': 'application/json'})
    try:
        with closing(opener(request, timeout=30)) as response:
            body = json.load(response)
    except urllib.error.URLError:
        raise Failure('cache purge request failed') from None
    require(body.get('success') is True, 'cache purge was refused')


def anonymous_status(url, opener=urllib.request.urlopen):
    request = urllib.request.Request(url, method='HEAD', headers={'Cache-Control': 'no-cache'})
    try:
        with closing(opener(request, timeout=30)) as response:
            return response.status
    except urllib.error.HTTPError as error:
        return error.code
    except urllib.error.URLError:
        raise Failure('could not reach the public host') from None


def withdraw(s3, version, secrets, sleep=time.sleep, opener=urllib.request.urlopen):
    """Delete, check absence at the origin, purge the exact URLs, then check what a visitor gets.

    Deleting the object does not clear a cached copy (the #1119 drill): the purge is not optional.
    """
    require(VERSION.fullmatch(version), 'not a version')
    cand = Candidate(f'alder-{version}-x86_64.iso', version, 0, '', Path('.'))
    keys = cand.keys()
    for key in keys:
        meta = head(s3, key)
        if meta is not None:
            s3.delete_object(Bucket=BUCKET, Key=key, IfMatch=meta['ETag'])
        require(head(s3, key) is None, 'object still present after deletion')
        print('removed', key, flush=True)
    urls = [public_url(k) for k in keys]
    purge(secrets['CLOUDFLARE_PURGE_TOKEN'], secrets['CLOUDFLARE_ZONE_ID'], urls, opener)
    print('purged', len(urls), 'URLs', flush=True)
    for url in urls:
        for attempt in range(6):
            code = anonymous_status(url, opener)
            if code in (403, 404):
                break
            sleep(10)
        else:
            raise Failure(f'a visitor still gets HTTP {code} for {url.rsplit("/", 1)[1]}')
    print('visitors get 403 or 404 for every URL', flush=True)


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest='command', required=True)
    for name in ('verify', 'plan', 'upload'):
        sub.add_parser(name).add_argument('directory')
    app = sub.add_parser('approval')
    app.add_argument('comments')
    app.add_argument('sha256')
    app.add_argument('--report', action='store_true', help='print, but do not fail, when not approved')
    sub.add_parser('withdraw').add_argument('version')
    sub.add_parser('withdraw-plan').add_argument('version')
    args = parser.parse_args(argv)
    try:
        if args.command == 'verify':
            cand = load(args.directory)
            print(f'ok: {cand.name} {cand.size} bytes sha256:{cand.sha256}')
        elif args.command == 'plan':
            cand = load(args.directory)
            print(f'would write {len(cand.keys())} objects to {BUCKET}, never over an existing one:')
            for key in cand.keys():
                print(' ', public_url(key))
        elif args.command == 'approval':
            require(SHA.fullmatch(args.sha256), 'not a SHA-256')
            data = json.loads(Path(args.comments).read_text())
            comments = [c for page in data for c in (page if isinstance(page, list) else [page])]
            approvers = tuple(a for a in os.environ.get('RELEASE_APPROVERS', '').replace(',', ' ').split() if a)
            ok = approval(comments, args.sha256, approvers)
            print('approval on #1120 for sha256:' + args.sha256 + ':', 'recorded' if ok else 'NOT recorded')
            if not ok and not args.report:
                raise Failure('the exact candidate is not approved on #1120')
        elif args.command == 'upload':
            cand = load(args.directory)
            with closing(client(credentials(os.environ))) as s3:
                upload(s3, cand)
            print('PASS: uploaded, re-read and verified', cand.name)
        elif args.command == 'withdraw-plan':
            require(VERSION.fullmatch(args.version), 'not a version')
            cand = Candidate('', args.version, 0, '', Path('.'))
            print(f'would delete from {BUCKET} and purge the cache for:')
            for key in cand.keys():
                print(' ', public_url(key))
        elif args.command == 'withdraw':
            secrets = credentials(os.environ, purge=True)
            with closing(client(secrets)) as s3:
                withdraw(s3, args.version, secrets)
            print('PASS: withdrawn and purged', args.version)
    except Failure as error:
        print(f'FAIL: {error}', file=sys.stderr)
        return 1
    except (OSError, ValueError, KeyError, TypeError):
        print('FAIL: input error', file=sys.stderr)
        return 1
    except Exception:  # noqa: BLE001 - never print SDK errors, which can carry request details
        print('FAIL: service or setup error. Check the bucket for a partial upload before retrying.', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
