# Release handoff to R2 (#1128)

[`release-iso.yml`](../../.github/workflows/release-iso.yml) takes the installer ISO that [`iso.yml`](../../.github/workflows/iso.yml) built and signed on `main` (#1241) to the `alder-iso-releases` bucket, which `download.alderlinux.dev` serves, or withdraws a version again. [`release.py`](release.py) does the work; [`verify-candidate.sh`](verify-candidate.sh) is the visitor's check. This is not the private rehearsal ([`../iso-staging`](../iso-staging/README.md)), which never touches this bucket.

## What it refuses

- Anything but a person starting it by hand, from `main`. No push, pull-request or schedule trigger.
- An ISO that is not the artifact of a successful `installer ISO` run of `main`; signatures (`SHA256SUMS`, `manifest.json`) that do not verify with the identity `https://github.com/alderlinux/alder/.github/workflows/iso.yml@refs/heads/main`; a name, version, architecture, size or SHA-256 that disagrees between the file, the checksum file and the signed manifest.
- An upload without the owner's recorded approval of **that SHA-256** on #1120: a comment by a member of the organisation with the line `Release approved: sha256:<64 hex>` (and `Release approval withdrawn: sha256:<64 hex>` to take it back; the latest line for those bytes wins). This is a record. Every agent acts through the owner's account, so the barrier is the environment's required reviewer below.
- Overwriting: if any of the five objects of the version exists, nothing is written. The multipart completion and the small objects are also conditional (`If-None-Match: *`).
- Missing secrets: the real job stops before it reads a file, naming the missing secret (never a value).

An upload writes `iso/<version>/<iso>`, then `SHA256SUMS`, `manifest.json` and the two `.sigstore.json` bundles, each re-read in full and hashed (a multipart ETag is not a checksum). Corrupt storage is detected and removed. The version is `testing-<12 hex of the payload commit>`; the URL is immutable and never reused.

A withdrawal deletes the five objects, checks each is gone at the origin, **purges the exact URLs from Cloudflare's cache** (deleting an object does not clear a cached copy: the #1119 drill), then asks as an anonymous visitor and fails unless every URL answers 403 or 404.

## Dry run

`gh workflow run "release ISO" --ref main -f iso_run=<run id of installer ISO>` (`dry_run` defaults to true) runs the handoff's tests, downloads the candidate, verifies it as above, reports whether the approval is recorded and prints the objects it would write. It has no environment and no secrets, and writes nothing. `-f action=withdraw -f version=testing-<12 hex>` prints a withdrawal plan the same way.

## Owner setup, once (nothing here exists yet)

1. **Environment.** Repository Settings, Environments, New environment: `release`. Add yourself as a required reviewer and restrict deployment branches to `main`. (Without this, a run with `dry_run: false` would create an unprotected `release` environment on first use; it would hold no secrets, so it would stop at the check above.)
2. **R2 credential.** Cloudflare dashboard, R2, Manage API tokens, Create API token: permission **Object Read & Write**, scoped to **only** the bucket `alder-iso-releases`, no expiry you cannot live with. Take the S3 credentials, not the API token value, from the result.
3. **Environment secrets** (on `release`, not repository secrets):
   - `R2_ACCOUNT_ID`: the 32-hex account id.
   - `R2_RELEASE_ACCESS_KEY_ID`: the S3 access key id (32 hex).
   - `R2_RELEASE_SECRET_ACCESS_KEY`: the S3 secret (64 hex).
   - `CLOUDFLARE_PURGE_TOKEN`: a separate API token with only **Zone, Cache Purge** on the `alderlinux.dev` zone. Needed for withdrawals only.
   - `CLOUDFLARE_ZONE_ID`: the zone id of `alderlinux.dev` (32 hex). Withdrawals only.
4. **Hostname.** Attach `download.alderlinux.dev` to `alder-iso-releases` (R2, the bucket, Settings, Custom Domains), as in [`../iso-staging/delivery.md`](../iso-staging/delivery.md). Keep `r2.dev` disabled.
5. **First real run**, after #158 hands over an exact candidate and you record `Release approved: sha256:<hash>` on #1120: dry run, read the summary, then run again with `dry_run=false` and approve the deployment. Then verify the live URL as a visitor (#1120).

Never use the owner's local tokens or the staging credential in CI. Rotate the R2 token after a leak or when it is no longer needed.

## Tests

```sh
python3 -I -B -m unittest discover -b -s tools/iso-release
```

Synthetic bytes and a fake bucket: consistency checks, approval parsing, refusal to overwrite, part failure and abort, corrupted and truncated storage, delete-then-purge order, a surviving cached copy failing the run, and no client created without every secret. **Not tested:** a real R2 bucket or Cloudflare account (no credential exists), conditional writes against the provider's real behaviour, and `cosign verify-blob` on a real signed candidate (that needs the first `installer ISO` run).

## Not here yet

The draft GitHub Release (notes, known issues, link, verification instructions) and its link checks, and the live-URL visitor check (#1120). #161 (branch protection) is deferred.
