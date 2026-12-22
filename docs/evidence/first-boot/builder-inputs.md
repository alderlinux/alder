# First Boot: private builder inputs, 14 December 2026

Part of [#1002](https://github.com/alderlinux/alder/issues/1002). These are
**build inputs**, not a bootable Alder image. The [builder decision](../../installer-anaconda.md#private-iso-builder)
applies throughout. The installer must work offline; that does not mean
the OS can be compiled without fetching dependencies.

## Source

From the repository root with Git 2.53.0, export the reviewed **tree**, not
the working directory. The timestamp below reproduces this run's tar header.
For a new revision, recheck every `COPY` source in the [recipe](../../../image/Containerfile),
review the tracked content and record a new digest. A path list alone does
not prove the contents are safe.

```sh
set -eu
umask 077
mkdir -p target
out=$(mktemp -d target/first-boot.XXXXXXXX)
rev=81986250d820a82c007ac993b1a0c4d5ae719b94
git archive --format=tar --mtime=2026-12-14T22:25:24Z "$rev^{tree}" \
  .containerignore .dockerignore Cargo.toml Cargo.lock rust-toolchain.toml LICENSE \
  crates apps tools design/tokens.json design/fonts design/assets \
  image/Containerfile image/rootfs image/kmods/build.sh image/check-release.sh \
  > "$out/src.tar"
printf '%s  %s\n' 9aa4e65250d180416d11aedfb778a1ced26b5319243c15e5be664833ecfba215 \
  "$out/src.tar" | sha256sum -c -
```

This excludes `.git`, local build outputs, `image/dev` and `image/vm`. Keep
both ignore files: the [release check](../../../image/check-release.sh)
requires them. Do not use the VM development build wrapper; it generates
keys and builds an additional overlay based on `base` rather than `release`.

## Public upstream inputs

Selected Linux/amd64 manifests, not multi-platform index digests:

| Upstream | Manifest SHA-256 |
| --- | --- |
| `quay.io/fedora/fedora-bootc:45` (45.20261213.0) | `057ffd11f16249e44cdb78540b3fdf1b5ef14b96f4c091c22dd1bf1c49e10db9` |
| `ghcr.io/osbuild/image-builder-cli:latest` | `ef20892323b553afefb5234b8dd6c50ee8b1ebf25098bcba9925a2642325d0d9` |

Do not resolve the mutable tags again to reproduce this run. Fetched through
HTTPS, checked each manifest, configuration and layer against its descriptor
(size and SHA-256), and presented two OCI layouts and the source archive on
a read-only data disk. This is **not installer media**. The checks establish
content identity, not publisher signatures. No host container store or
registry credentials were passed to the guest.

## Guest checks

Fresh Fedora 45 overlay, plain UEFI, KVM, six vCPUs, 12 GiB RAM, 120 GiB
virtual disk, no NIC, no host shares. Rechecked input hashes in the guest.
Attached a scratch file to a guest loop device read-only, checked the
read-only flag and detached it. The builder container ran without privileges
or networking for the version and CLI checks only. `image-builder` reported
92.0.0 (`fec9bd357c49a50b611aa4d0844126252ae81e62`); `build --help`
listed `--bootc-ref` and `--bootc-installer-payload-ref`. The version report
listed osbuild 199, while `rpm -q osbuild` in that container returned
`198-1.20261210115003483567.main.1.gb4868a21.fc44`. Keep both observations;
CLI help does not establish compatibility for assembly.

The guest's Podman 6.1.3 store reported the two expected manifest digests
after local OCI import. Named the Fedora base `quay.io/fedora/fedora-bootc:45`
inside this empty store; `bootc --version` reported 1.17.1. From a fresh
extraction with no `.git` or `image/dev`:

```sh
bash image/check-release.sh
podman build --network=none --pull=never --target release \
  --build-arg ALDER_BUILD=private-8198625 -f image/Containerfile \
  -t localhost/alder:private-8198625 .
```

The source check passed. The **no-network build failed** on the first
`dnf install` in the build stage: it could not resolve the Fedora metalink
host (curl error 6). The overlay, seed disk and firmware variables were
discarded. This negative control distinguishes the dependency fetch needed
by the builder from Anaconda's untested network requirements. It says
nothing about installation from an embedded payload.

For the next build, restrict access to upstream dependencies inside a new
builder, retain `--pull=never` and verify the imported base again. Record
any additional RPM and Cargo sources. Do not replace the release target
with a development image, skip verification or treat a local name as an
installed update source. The [remaining steps](../../installer-anaconda.md#minimal-prototype)
require a verified release payload, a separate installer runtime and a
chosen test update reference before the no-NIC rehearsal.
