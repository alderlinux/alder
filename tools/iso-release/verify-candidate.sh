#!/usr/bin/env bash
# Check a downloaded candidate (`alder-iso` and `alder-iso-verification` extracted into one directory)
# the way a visitor would, with the pinned identity, then check that the files agree (release.py).
# The workflow calls this in both of its jobs; it needs cosign and no credential.
set -euo pipefail
dir=${1:?directory}
signer=https://github.com/alderlinux/alder/.github/workflows/iso.yml@refs/heads/main
issuer=https://token.actions.githubusercontent.com
here=$(cd "$(dirname "$0")" && pwd)
cd "$dir"
for f in SHA256SUMS manifest.json; do
  cosign verify-blob --bundle "$f.sigstore.json" --certificate-identity "$signer" \
    --certificate-oidc-issuer "$issuer" "$f"
  # A signature by anything else must be refused.
  if cosign verify-blob --bundle "$f.sigstore.json" --certificate-identity "${signer/iso.yml/other.yml}" \
       --certificate-oidc-issuer "$issuer" "$f" >/dev/null 2>&1; then
    echo "a wrong identity verified"; exit 1
  fi
done
python3 -I -B "$here/release.py" verify .
