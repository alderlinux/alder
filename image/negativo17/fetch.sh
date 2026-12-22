#!/usr/bin/bash
# usage: fetch.sh <outdir>
# Fetches every file of packages.lock into <outdir>/rpms and <outdir>/srpms: from Alder's copy in
# its own registry, else from negativo17 itself (#1464). Where a file came from does not matter:
# it must have the sha256 the lock records and a signature by negativo17's key, which is committed
# beside this script. Anything missing or different fails the build.
#   NEGATIVO17_CACHE     registry repository holding the copy (default ghcr.io/alderlinux/alder;
#                        empty: no copy). The blobs are addressed by the lock's sha256, so no tag
#                        and no index is read.
#   NEGATIVO17_UPSTREAM  default https://negativo17.org/repos/nvidia
#   NEGATIVO17_LOCK      default packages.lock beside this script
set -euo pipefail

out=${1:?usage: fetch.sh <outdir>}
here=$(dirname "$(readlink -f "$0")")
cache=${NEGATIVO17_CACHE-ghcr.io/alderlinux/alder}
upstream=${NEGATIVO17_UPSTREAM:-https://negativo17.org/repos/nvidia}
lock=${NEGATIVO17_LOCK:-$here/packages.lock}
key=$here/RPM-GPG-KEY-slaanesh

die() { echo "negativo17: $*" >&2; exit 1; }
get() { curl -fsSL --connect-timeout 20 --retry 3 --speed-limit 100000 --speed-time 30 "$@"; }

release=$(awk '$1 == "fedora" { print $2 }' "$lock")
host=$(rpm -E %fedora)
[ "$release" = "$host" ] || die "the lock is for Fedora $release and this is Fedora $host: run update.sh"

db=$(mktemp -d)
trap 'rm -rf "$db"' EXIT
rpmkeys --dbpath "$db" --import "$key"

token=
if [ -n "$cache" ]; then
  registry=${cache%%/*} repository=${cache#*/}
  token=$(get "https://$registry/token?service=$registry&scope=repository:$repository:pull" 2>/dev/null \
    | sed -n 's/.*"token":"\([^"]*\)".*/\1/p') || token=
  [ -n "$token" ] || echo "negativo17: the copy at $cache cannot be read; using $upstream" >&2
fi

mkdir -p "$out/rpms" "$out/srpms"
count=0
while read -r sum dir file; do
  case $sum in ''|'#'*|fedora) continue ;; esac
  [[ $sum =~ ^[0-9a-f]{64}$ && $file =~ ^[A-Za-z0-9._+-]+\.rpm$ ]] || die "bad line in the lock: $sum $dir $file"
  case $dir in
    x86_64) dest=$out/rpms/$file ;;
    SRPMS) dest=$out/srpms/$file ;;
    *) die "bad directory in the lock: $dir" ;;
  esac
  from=
  if [ -n "$token" ] && get -H "Authorization: Bearer $token" -o "$dest" \
       "https://$registry/v2/$repository/blobs/sha256:$sum" 2>/dev/null; then
    from=$cache
  elif get -o "$dest" "$upstream/fedora-$release/$dir/$file"; then
    from=$upstream
  else
    die "$file is neither in the copy (${cache:-none}) nor at $upstream"
  fi
  echo "$sum  $dest" | sha256sum --check --status || die "$file from $from does not match the sha256 in the lock"
  # "all" requires a signature as well as the digests: without it an unsigned package passes.
  rpmkeys --dbpath "$db" --define '_pkgverify_level all' --checksig "$dest" >/dev/null \
    || die "$file from $from is not signed by the key in $key"
  echo "negativo17: $file from $from"
  count=$((count + 1))
done < "$lock"
[ "$count" -gt 0 ] || die "the lock names no files"
