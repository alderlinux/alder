#!/usr/bin/env bash
# usage: check-sigpolicy.sh <image>   (issue 74)
# The image ships a containers signature policy: an image from ghcr.io/alderlinux/alder is accepted
# only with a cosign signature made by the release key (/usr/share/alder/alder-release.pub), and
# everything else still works. Two parts:
#   1. the files are in the image and say what they must;
#   2. the image's own skopeo, with that policy (the scope rewritten to a throwaway local registry),
#      accepts an image signed by a key it trusts and refuses an unsigned one and one signed by
#      another key. Part 2 needs `cosign` on PATH for the accept case and the other-key case; without
#      it only the unsigned case runs and the script says so.
set -euo pipefail
img=${1:?usage: check-sigpolicy.sh <image>}
work=$(mktemp -d)
cid=
cleanup() { [ -n "$cid" ] && podman rm -f "$cid" >/dev/null 2>&1 || true; rm -rf "$work"; }
trap cleanup EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }

# --- 1. the files -------------------------------------------------------------------------------
podman run --rm "$img" cat /usr/share/containers/policy.json > "$work/policy.json"
podman run --rm "$img" cat /usr/share/containers/registries.d/alder.yaml > "$work/alder.yaml"
podman run --rm "$img" cat /usr/share/alder/alder-release.pub > "$work/release.pub"
podman run --rm "$img" sh -c '! test -e /etc/containers/policy.json' \
  || fail "/etc/containers/policy.json exists in the image and would override the shipped policy"

# bootc refuses an enforcing origin (ostree-image-signed) when the policy's default is exactly
# insecureAcceptAnything, so the default is reject and every other transport and registry is
# listed as accepted: nothing but ghcr.io/alderlinux/alder gets stricter.
jq -e '.default == [{"type":"reject"}]' "$work/policy.json" >/dev/null \
  || fail "default must be exactly [reject] (bootc refuses an insecureAcceptAnything default)"
jq -e '.transports.docker[""] == [{"type":"insecureAcceptAnything"}]' "$work/policy.json" >/dev/null \
  || fail "other registries must stay accepted (podman, Groves)"
for t in containers-storage oci oci-archive dir docker-archive docker-daemon; do
  jq -e --arg t "$t" '.transports[$t][""] == [{"type":"insecureAcceptAnything"}]' "$work/policy.json" >/dev/null \
    || fail "transport $t must stay accepted (the installer's embedded store, local copies)"
done
jq -e '.transports.docker["ghcr.io/alderlinux/alder"] == [{"type":"sigstoreSigned","keyPath":"/usr/share/alder/alder-release.pub","signedIdentity":{"type":"matchRepository"}}]' \
  "$work/policy.json" >/dev/null || fail "ghcr.io/alderlinux/alder must require sigstoreSigned with the release key"
grep -q '^-----BEGIN PUBLIC KEY-----$' "$work/release.pub" || fail "alder-release.pub is not a PEM public key"
openssl pkey -pubin -in "$work/release.pub" -noout 2>/dev/null || fail "alder-release.pub does not parse"
grep -q 'use-sigstore-attachments: true' "$work/alder.yaml" && grep -q 'ghcr.io/alderlinux/alder:' "$work/alder.yaml" \
  || fail "registries.d must turn on use-sigstore-attachments for ghcr.io/alderlinux/alder"
echo "ok: policy, registries.d and key present and as required"

# --- 2. behaviour -------------------------------------------------------------------------------
port=$((20000 + RANDOM % 20000))
cid=$(podman run -d --rm -p 127.0.0.1:$port:5000 docker.io/library/registry:2)
for _ in $(seq 30); do curl -sf "http://127.0.0.1:$port/v2/" >/dev/null && break; sleep 1; done
repo=127.0.0.1:$port/alder
push() { # name -> digest
  printf 'FROM scratch\nLABEL sigpolicy=%s\n' "$1" > "$work/Containerfile.$1"
  podman build -q -t "localhost/sigpolicy:$1" -f "$work/Containerfile.$1" "$work" >/dev/null
  podman push -q --tls-verify=false --digestfile "$work/dg.$1" "localhost/sigpolicy:$1" "docker://$repo:$1"
  cat "$work/dg.$1"
}
unsigned=$(push unsigned)
if command -v cosign >/dev/null; then
  export COSIGN_PASSWORD=x
  (cd "$work" && cosign generate-key-pair --output-key-prefix trusted >/dev/null && cosign generate-key-pair --output-key-prefix other >/dev/null)
  signed=$(push signed); foreign=$(push foreign)
  sign() { cosign sign --yes --key "$work/$1.key" --use-signing-config=false --tlog-upload=false --new-bundle-format=false \
             --allow-insecure-registry "$repo@$2" >/dev/null 2>&1; }
  sign trusted "$signed"; sign other "$foreign"
  cp "$work/trusted.pub" "$work/release.pub"
else
  echo "note: cosign not on PATH, so the accept case and the other-key case are skipped"
fi
sed "s#ghcr.io/alderlinux/alder#$repo#" "$work/policy.json" > "$work/policy.local.json"
sed "s#ghcr.io/alderlinux/alder#$repo#" "$work/alder.yaml" > "$work/alder.local.yaml"
trial() { # digest -> exit status of the image's skopeo under the policy
  podman run --rm --network host -v "$work/policy.local.json:/usr/share/containers/policy.json:ro,Z" \
    -v "$work/alder.local.yaml:/usr/share/containers/registries.d/alder.yaml:ro,Z" \
    -v "$work/release.pub:/usr/share/alder/alder-release.pub:ro,Z" "$img" \
    skopeo copy --src-tls-verify=false "docker://$repo@$1" dir:/tmp/out >"$work/out" 2>&1
}
if trial "$unsigned"; then fail "an unsigned image was accepted"; fi
grep -q 'signature was required, but no signature exists' "$work/out" || { cat "$work/out"; fail "unsigned: refused, but not for the missing signature"; }
echo "ok: unsigned image refused ($(tail -c 90 "$work/out" | tr '\n' ' '))"
if [ -n "${signed:-}" ]; then
  trial "$signed" || { cat "$work/out"; fail "an image signed by the trusted key was refused"; }
  echo "ok: image signed by the trusted key accepted"
  if trial "$foreign"; then fail "an image signed by another key was accepted"; fi
  grep -q 'signature verification failed' "$work/out" || { cat "$work/out"; fail "foreign: refused, but not for a bad signature"; }
  echo "ok: image signed by another key refused"
fi
echo "ok: signature policy"
