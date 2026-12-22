# Rehearsing the download hostname

**Plan, not authorization.** [#1127](https://github.com/alderlinux/alder/issues/1127) covers isolation and routing. [#1119](https://github.com/alderlinux/alder/issues/1119) covers transfer and withdrawal. A working URL does not authorize publication. The installed update registry, signing keys and permission to promote an image are separate.

## What stays private

| Boundary | Data allowed | Access |
| --- | --- | --- |
| Disposable installer lab | Private media and observations | Local operator only. No upload. |
| `alder-iso-staging` | Generated fixtures only | Private S3 credentials scoped to this bucket, short-lived. No public host. |
| Proposed throwaway delivery bucket | One reviewed synthetic fixture per run | Different temporary writer restricted to this bucket. Only this bucket may serve the approved test hostname. |
| `alder-iso-releases` | Only approved public bytes, never candidate storage | No test access. Production writes require the separate protected promotion path ([#161](https://github.com/alderlinux/alder/issues/161), [#1128](https://github.com/alderlinux/alder/issues/1128)). |

The two private buckets are owner-reported, not independently verified. The third bucket is a proposal, **not provisioned**. A [custom domain](https://developers.cloudflare.com/r2/buckets/public-buckets/) exposes a bucket, not a trusted path prefix. If a separate test bucket and temporary route are not approved, stop at the [private client check](README.md). Do not repoint that client. There is no need for a Worker or a paid website plan for this proposal.

## Change window

1. Record the owner, time limit, budget, exact proposed hostname (`download-test.alderlinux.dev`), bucket, writer scope, fixture size, object name, intended anonymous checks and teardown operator. Obtain owner approval **before** account changes or exposure. Keep `r2.dev` disabled everywhere. Check all custom domains, public access indicators, policies, existing objects, unfinished uploads and outstanding credentials in the owner's dashboard. Resolve unknown access before writing. Never share the dashboard, keys, tokens or full account endpoints in the evidence.
2. Confirm the zone and test bucket are in the same Cloudflare account. Registration remains at Porkbun. The [owner's DNS cutover](https://github.com/alderlinux/alder/issues/1127#issuecomment-7873636048) put the zone on Cloudflare; GitHub Pages still serves the site. Compare apex, `www`, organization verification, mail, other records and DNSSEC state to the saved zone inventory. Verify HTTPS for apex and `www`, redirect, and site content. Stop for a hostname collision, unexpected wildcard, TLS or delegation problem. **Do not change nameservers, apex, `www`, registrar, proxy settings for the site or unrelated records.**
3. Generate the fixture independently of any real media. Record its byte count and SHA-256 locally before uploading. Use a fresh, never-reused key, no overwrite, no content encoding and a known `Content-Length`. Use authenticated multipart S3 for upload, not the visitor endpoint. Verify the private object first. The test bucket must contain nothing else. Avoid visiting the URL before the upload: an earlier 404 can be cached.
4. Connect the approved test hostname to that bucket through **R2 → Settings → Custom Domains**, reviewing the proposed DNS change before confirmation. Do not create a CNAME to `r2.dev`. Wait for active status, then check the hostname and certificate with normal TLS verification from a clean client. Recheck both private buckets have no public routes and the website is unchanged. Stop and roll back on any discrepancy.

## What a clean client must prove

No S3 credentials, signed URLs, cookies, alternate origin, insecure TLS, redirects to another host or previously cached file. Use only the approved test origin and fixture. Collect status codes and sizes, not headers containing identifiers.

- Confirm a complete anonymous HTTPS GET returns `200`, the expected length and the independently recorded SHA-256. Separately interrupt a GET, retain its prefix, resume at that exact offset with a stable validator, and check `206`, `Content-Range`, remaining length and the combined file hash. Do not append a `200`. Require `416` starting at EOF. Check a small first, middle and last range against known bytes. An ETag is not the release checksum.
- Verify the approved public host does not list objects and does not accept anonymous writes. Use only the agreed synthetic control and a fresh disposable name. Confirm no mutation in the dashboard. A DNS failure, a challenge page or an unreachable endpoint does not establish correct permissions. Never exercise these checks against production.
- Repeat with a fixture **at least 4,453,496,832 bytes** and recheck the actual release size later. Record observed cache status, age if present, and response sizes on repeat requests. Cloudflare documents a [512 MB default cacheable size limit for Free](https://developers.cloudflare.com/cache/concepts/default-cache-behavior/#cacheable-size-limits). That is not an R2 storage ceiling. Do not promise a cache hit, assume every range came from origin or split the user download to fit the cache.

## Withdraw and roll back

For the planned drill remove the test reference, delete only the known fixture, check authenticated absence, and [purge the exact URL](https://developers.cloudflare.com/cache/how-to/purge-cache/purge-by-single-file/) and any configured variants. [Origin deletion does not invalidate cached copies](https://developers.cloudflare.com/r2/reference/consistency/). While the route is still active, verify neither a previously used full URL nor its byte ranges return fixture bytes. Record the responses. If exposure is unexpected, **disable the route immediately** instead of keeping it up for evidence.

Disable public access on the test domain, remove its association, and check for residual DNS records and other routes. Verify from outside again after DNS expiry. Remove any known unfinished uploads and invalidate the temporary writer. Confirm revocation after propagation. Remove local credentials, then retire the empty test bucket under the approved plan. Recheck the website, its certificate and the unchanged private buckets. If the provider cannot confirm isolation, leave publication blocked. Record redacted before/after results, including tests not completed.

For a future separately approved release, `download.alderlinux.dev` would connect **only** to the public release bucket using the same reviewed custom-domain procedure. GitHub Pages links to the versioned immutable object; GitHub Releases carries the notes and small verification assets. Never replace bytes under an existing URL. Withdrawal also needs the website links, release metadata and any torrent/web-seed references removed or marked withdrawn, with a notice and a newly qualified replacement under a new URL. Disconnecting the download hostname does not require taking down the website. Already downloaded or peer-shared copies cannot be recalled. This plan neither sets a retention period nor grants the [public release approval](https://github.com/alderlinux/alder/issues/1120).
