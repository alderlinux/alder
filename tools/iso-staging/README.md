# Private ISO-size transfer rehearsal

[Storage isolation, #1127](https://github.com/alderlinux/alder/issues/1127). This is a **private S3 client check**, not publication, not a release gate and not an installer build. It never reads an ISO. Nothing here configures DNS or public access, and the installed OS does not need this SDK.

## Local checks (no Cloudflare account)

From the repository root on Linux, with CPython 3.13 and a non-root user:

```sh
python3 -m venv target/staging
py=target/staging/bin/python
"$py" -m pip --isolated install --only-binary=:all: --require-hashes -r tools/iso-staging/requirements.txt
"$py" -IB -m unittest discover -s tools/iso-staging
```

Only dependency installation needs network access. The tests intercept the SDK transport with a synthetic S3 responder. They exercise request construction, part ordering, signed payload hashes, interrupted reads, range and checksum checks, cleanup, unexpected destinations and credential-file restrictions. They do not check provider behavior, validate a real credential or establish how the provider enforces its scope.

## Before any remote run

1. Obtain owner approval for a private synthetic transfer, including metered operations and storage. Keep the staging bucket empty of release material and private: no public custom domain or `r2.dev` access. Keep the release bucket and its write permissions separate. Do not use a global key, an account-wide token or a token disclosed in a conversation. Revoke disclosed credentials, including associated S3 credentials, before proceeding.
2. On a trusted workstation provision short-lived **Object Read & Write** for **only** `alder-iso-staging`. Check this in the provider's dashboard; the client cannot establish token scope by reading a local label. Never probe production to find out. Do not run this from CI, with debug logging, in a checkout supplied by an untrusted party or with an untrusted Python/AWS environment.
3. Provision the credentials privately outside the checkout. The owner-only directory `~/.config/alderlinux` (0700) must contain one regular `r2-staging.json` file (0600, no links) with precisely these string fields: `bucket` (`alder-iso-staging`), `endpoint_url` (the default HTTPS account endpoint without trailing slash), `aws_access_key_id` and `aws_secret_access_key` (S3 credentials, **not** the Cloudflare API token). Never put values in command arguments, issues, logs or screenshots. Use only the default jurisdiction for this check.

## Private transfer

```sh
# Only after the checks and approval above. Small first: 8 MiB + 4 KiB.
"$py" -IB tools/iso-staging/rehearse.py --private-staging
# Separately, after small success and approval for ~4.45 GB in each direction:
"$py" -IB tools/iso-staging/rehearse.py --private-staging --baseline
```

The baseline is the [measured private size](../../docs/evidence/first-boot/deployment.md), not the final installer requirement. A random test name under `rehearsal/` is reported locally for recovery. The only upload is generated, offset-marked data. Part hashes are signed by the SDK. The transfer checks the reported length and ETag, interrupts a full read after 1 MiB + 73 bytes, then requires a matching `206`, exact `Content-Range`, byte count and end-to-end SHA-256. The multipart ETag is an object validator, **not** the file checksum. A request starting at EOF must fail with `416`.

On ordinary failure the client attempts to abort its multipart upload or remove its own marked object. A pass requires a final signed HEAD returning `404`. Timeouts can have ambiguous outcomes, and a crash can prevent cleanup. If any operation fails, check that exact object and incomplete upload in the staging console before retrying. Do not delete a replacement, empty the bucket, grant more access, turn off verification or treat a denial as proof of deletion. Revoke the staging token after the drill and remove the local credential file. Keep only redacted outcomes.

## Still separate

See the [proposed delivery route and rollback procedure](delivery.md). A signed request is not a visitor download. [#1119](https://github.com/alderlinux/alder/issues/1119) needs a separately approved HTTPS test route carrying only synthetic material, complete anonymous download, access restrictions, cache and withdrawal checks. No staging or release bucket needs to become public for the private check. [#1120](https://github.com/alderlinux/alder/issues/1120) requires the qualified signed installer and owner approval, including an independently trusted signature check from a clean client.
