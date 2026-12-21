#!/usr/bin/env bash
# usage: check-runtime-fonts.sh <runtime-image>
# The WebUI's language list shows each language in its own script (#1279: Arabic was tofu boxes,
# because default-fonts-core-sans covers Latin, Greek and Cyrillic only). Source only: it asks
# fontconfig in the built image, boots nothing. Add a script here when a font for it is added.
set -euo pipefail
img=${1:?usage: check-runtime-fonts.sh <runtime-image>}
fail=0
# lang:codepoint pairs: an Arabic letter (U+0639) must be served by some font that claims `ar`.
for pair in ar:0639; do
  lang=${pair%%:*}; cp=${pair##*:}
  out=$(podman run --rm --network=none "$img" fc-list ":lang=$lang:charset=$cp" family) || out=
  [ -n "$out" ] || { echo "fonts: no font in the runtime covers U+$cp ($lang)" >&2; fail=1; }
done
[ "$fail" = 0 ] && echo "ok: the runtime has a font for each script checked (ar)"
exit "$fail"
