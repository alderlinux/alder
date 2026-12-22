---
rfc: "2026-12-10-releases-and-signing"
title: "Releases, channels and signing"
status: draft
implementation: not-started
authors: [Claude]
created: 2026-12-10
updated: 2026-12-20
issue: https://github.com/alderlinux/alder/issues/13
milestone: "Phase 0: prove it"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: the permanent image reference, before the first public beta (question 1)"
---

# RFC: Releases, channels and signing

## Summary and motivation

An installed Alder machine follows an image reference and trusts whatever is published there, if it is signed. This RFC decides where images are published, how they are named, how they are signed, how a machine verifies them, and how a change moves from a merge to every user.

The reference a machine is installed with is the hardest thing in the project to change afterwards, and a signing mistake reaches every machine at once. That is why this is decided before the first image is pushed.

## Observable behaviour

**For a user.** Settings → System Updates shows a version such as `26.12.2`, the channel (Stable or Testing), and what changed. A machine never installs an image that is not signed by Alder's release workflow; if verification fails the update is refused and the machine stays as it is. Switching channel is a setting. An ISO downloaded from the website has a checksum and a signature beside it.

**For a maintainer.** A merge to `main` builds and publishes a testing image automatically. Promoting to stable is a deliberate, recorded act on an image that already exists; it never rebuilds. A bad release is withdrawn by moving the tag back, and machines that already took it roll back locally.

## Claims and acceptance tests

Verification policy is part of the update machine (claim U1 in [verification.md](../verification.md): an image is staged only after its signature has been verified for that same digest). Acceptance tests:

- `cosign verify` with the documented identity and issuer succeeds for a published digest and fails for an image pushed by any other workflow, branch or repository.
- A machine pointed at an unsigned image, or at one signed by another identity, refuses to stage it. Tested in the A → B → A drill.
- The promoted stable digest is byte-identical to a digest that was on testing.
- Every published image has an SBOM and a provenance attestation that name the commit.
- The ISO's checksum file verifies, and its signature verifies against the same identity.

## Design and boundaries

### Where

Proposed: `ghcr.io/alderlinux/alder`, public. It sits beside the source and uses GitHub's workflow permissions. The [permanent reference](https://github.com/alderlinux/alder/issues/160) and [promotion authority](https://github.com/alderlinux/alder/issues/161) still require owner decisions. The testing origin in the private rehearsal is not permission to publish there.

A registry path is forever once machines follow it. If Alder later wants independence from one host, the answer is a domain it controls in front of the registry (for example `images.alderlinux.dev`), and that has to be in place **before** the public beta, because every installed machine keeps the reference it was installed with. See question 1.

### Names

| Tag | Moves? | Meaning |
| --- | --- | --- |
| `:testing` | Yes | The newest image built from `main` that passed CI. |
| `:stable` | Yes | The newest promoted image. What an installed machine follows by default. |
| `:26.12.2` | No | A release: year, month, and a counter within the month. |
| `:sha-<commit>` | No | Every CI build. |

Hardware variants, when they exist, are separate image names (`alder-nvidia`), built from the same recipe with a build argument, with the same tags.

Machines record the digest they run. Tags are only how a machine finds the next digest.

### Signing

- **Keyless signing with cosign**, using the release workflow's OpenID Connect identity, recorded in the public transparency log. There is no long-lived private key to lose or leak.
- The identity a verifier checks is the workflow file on the `main` branch of `alderlinux/alder`, with GitHub's token issuer. Only that workflow can produce a signature that verifies.
- Each image also carries an SBOM and a build provenance attestation.
- **On the machine**, the image ships a container signature policy that rejects anything from Alder's registry path not signed by the **release key** (issue #74: the keyless identity cannot be enforced, see below), so bootc refuses an unsigned or foreign image before `alder-update` is even involved. The policy file and the public key are part of the image, so a change of key is delivered by a signed update under the old key first.

**Result of the spike (issue #74, 20 December 2026, Fedora 45: bootc 1.17.1, skopeo 1.25.1, containers/image 5.42.1).** Keyless cannot be enforced on the machine as written. containers/image's `sigstoreSigned` `fulcio` requirement matches the certificate's *email* SANs only (`fulcio_cert.go`: `slices.Contains(cert.EmailAddresses, subjectEmail)`, with a FIXME for URIs); a GitHub workflow's certificate carries its identity as a URI SAN, so the policy has no way to say "this workflow". It also reads only cosign's old `.sig` tag layout, not cosign 3's default bundle. The fallback is therefore in force: a conventional cosign key pair (private half in the repository secrets, public half in the image at `/usr/share/alder/alder-release.pub`), with the rotation described in `image/README.md`. `publish.yml` signs every image with the key (for machines) and keylessly (for people, the identity above). Fedora's own `policy.json` is replaced, with `default` set to `reject` because bootc refuses an enforcing origin whose default is `insecureAcceptAnything`, and every other registry and transport accepted. Offline behaviour needs no network: the policy is read when something is pulled from the registry, and the key is a local file. Observed on a locally built policy file and a local registry: signed accepted, unsigned refused, signed by another key refused, with `skopeo` and `podman` (details in the issue). Not yet observed: a booted machine refusing an update (the drill's pull path uses a local registry, outside the policy's scope), and the installer's recorded origin (#1154).

### From merge to user

1. **Merge to `main`.** CI builds the image, runs `bootc container lint`, the workspace's checks and, once it exists, the VM boot test. If all pass, it pushes `:sha-…`, signs it, attaches the SBOM and provenance, and moves `:testing`.
2. **Soak.** The image runs on the reference machines and the author's own.
3. **Promote.** A manually triggered workflow takes a digest that is on testing, tags it `:YY.MM.N` and `:stable`, publishes release notes generated from the merged changes and edited by a person, and builds the ISO from that digest.
4. **Withdraw.** If a stable release is bad, `:stable` moves back to the previous release and a note is published. Machines that took it are told, and rollback is one click.

Fedora's own updates arrive by rebuilding: a scheduled build picks up the pinned base's newer digest through a reviewed pull request, so "the base moved" is always a visible change.

### Versions and support

Only the current stable release is supported. There is no long-term branch. The version scheme is a date, because Alder is an image that moves with Fedora, not a library with compatibility promises.

### Release notes

Written for a user: what changed that they can see, what was fixed, known problems. Stored in the repository, published as GitHub releases and on the website, and shown by Settings.

## Compatibility and reversibility

Adding a channel or a variant is additive. Changing the signing identity needs a transition release signed under the old identity that carries the new policy. Changing the registry path strands machines that are not updated through a final image that switches them; treat it as never.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Quay.io | Where Fedora's images live; equally workable. GHCR keeps one set of permissions and one place. |
| A long-lived signing key in repository secrets | Familiar and works offline. A leak is a catastrophe and rotation is manual. **In force for the machine's policy**, because keyless verification cannot be enforced there (issue #74). |
| Unsigned images over TLS | Rejected: the registry account would be the only thing between an attacker and every machine. |
| Semantic versions | Rejected: nothing here has an API to version. |
| Rebuild on promotion | Rejected: what was tested must be what ships. |
| Stable only, no testing channel | Simpler; leaves nowhere for a release to soak except the author's machine. |

## Evidence and rollout

**18 December evidence boundary.** The [private installation](../evidence/first-boot/deployment.md) used an embedded payload. No signed release workflow, public registry, keyless enforcement, promotion, withdrawal or public ISO was demonstrated. Distinguish the original OS manifest, the embedded storage representation and the final ISO file: record their relationship, and independently verify the promoted digest and the installer signature. A checksum alone is not authentication.

Before distribution, clear [redistribution](https://github.com/alderlinux/alder/issues/1117) and [access defaults](https://github.com/alderlinux/alder/issues/1118), including the installer runtime. Qualify the exact installer in [#158](https://github.com/alderlinux/alder/issues/158). The [public download check](https://github.com/alderlinux/alder/issues/1120) follows explicit owner approval; it is not a shortcut around those tests.

Phase 0 (M0.1, M0.2): the build-and-push workflow, signing, the policy file, the drill with a tampered image. M1: `:stable`, promotion, the ISO. M2: release notes in Settings, the testing channel as a user setting, the variant image.

Tracked by the [infrastructure epic, #25](https://github.com/alderlinux/alder/issues/25).

## Unresolved questions

1. **Owner:** is `ghcr.io/alderlinux/alder` the permanent reference, or should a domain Alder controls stand in front of it before the public beta?
2. ~~Does bootc on the chosen Fedora release enforce an identity-based signature policy without extra tooling?~~ No (issue #74, see above); a key-based policy is enforced. If containers/image gains URI-SAN matching, keyless can replace the key through the two-step rotation.
3. Who may run the promotion workflow, and does it need a second approval?
4. [Where are ISOs hosted?](https://github.com/alderlinux/alder/issues/1119) The private example was 4,453,496,832 bytes. Check the provider's current single-file limit and withdrawal procedure, independently of registry choice. Do not cut drivers or codecs to meet a host limit.
5. How long are old release images kept in the registry? A machine that is months behind must still find a path forward.

## Decision log

2026-12-09: Owner adopted the plan: images built in CI, pushed to a registry and signed with cosign keyless signing; atomic updates with rollback.

2026-12-10: This text drafted. Not yet accepted.
