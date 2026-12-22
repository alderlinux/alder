#!/usr/bin/env bash
# usage: check-icons.sh <image>
# The icon theme is packaged as a theme (#1310): index.theme lists every directory and only those,
# Alder and hicolor have caches, every Alder launcher's icon exists, every SVG Alder ships parses,
# Alder is the default, and the two inherited themes are installed. Each run also plants a broken SVG
# and an unlisted directory in a copy of the theme and fails unless both are refused.
set -euo pipefail
img=${1:?usage: check-icons.sh <image>}
podman run --rm "$img" bash -euc '
  theme=/usr/share/icons/Alder

  # theme_faults <theme folder>: the folder against its index.theme, and every SVG in it.
  theme_faults() {
    local t=$1 listed present d f
    listed=$(sed -n "s/^Directories=//p" "$t/index.theme" | tr "," "\n" | sort)
    present=$(cd "$t" && find . -mindepth 2 -type f -name "*.svg" -printf "%h\n" | sed "s|^\./||" | sort -u)
    [[ "$listed" == "$present" ]] || { echo "index.theme lists [$(echo $listed)], the folders are [$(echo $present)]"; return 1; }
    for d in $listed; do
      for f in Size Context; do
        awk -v s="[$d]" -v k="$f=" "\$0==s{on=1;next} /^\[/{on=0} on&&index(\$0,k)==1{found=1} END{exit !found}" "$t/index.theme" \
          || { echo "index.theme: $d has no $f"; return 1; }
      done
    done
    find "$t" -name "*.svg" -print0 | xargs -0 xmllint --noout 2>&1 || return 1
  }

  fail() { echo "icons check: $*" >&2; exit 1; }
  theme_faults $theme || fail "the Alder theme is wrong"

  # The negative controls: the same function must refuse each planted fault.
  plant=$(mktemp -d)
  cp -a $theme "$plant/svg" && echo "<svg" > "$plant/svg/symbolic/places/broken-symbolic.svg"
  ! theme_faults "$plant/svg" >/dev/null || fail "a planted broken SVG was accepted"
  cp -a $theme "$plant/dir" && mkdir "$plant/dir/symbolic/planted" && cp "$theme"/symbolic/places/folder-symbolic.svg "$plant/dir/symbolic/planted/"
  ! theme_faults "$plant/dir" >/dev/null || fail "a directory missing from index.theme was accepted"

  # Alders other SVGs: app icons, the logo, the mark and the wallpapers.
  find /usr/share/icons/hicolor /usr/share/alder /usr/share/backgrounds/alder \
    \( -name "dev.alderlinux.*.svg" -o -name "alder-*.svg" -o -path "*/backgrounds/alder/*.svg" \) -print0 \
    | xargs -0 xmllint --noout || fail "an SVG Alder ships does not parse"

  for t in $theme /usr/share/icons/hicolor; do
    test -s $t/icon-theme.cache || fail "$t has no icon cache"
    test -z "$(find $t -name "*.svg" -newer $t/icon-theme.cache -print -quit)" || fail "$t: the cache is older than an icon"
  done
  grep -aq "folder-symbolic" $theme/icon-theme.cache || fail "the Alder cache does not list the glyphs"
  grep -aq "systemsettings" $theme/icon-theme.cache || fail "the Alder cache does not list the Settings tile"

  # The everyday apps the kit draws (#1374): the theme holds a tile under each name and the cache lists it.
  # A launcher that is in the image asks for that name; the Flatpak ones are checked by vm/drill.sh.
  for n in org.gnome.Calculator org.gnome.Calendar org.gnome.clocks org.gnome.Loupe org.gnome.Maps \
    org.gnome.Music org.gnome.Showtime org.gnome.Weather org.gnome.DiskUtility org.gnome.Papers \
    gnome-online-accounts-gtk org.gnome.Contacts org.gnome.Characters org.gnome.Snapshot \
    org.gnome.SimpleScan org.gnome.baobab org.gnome.Logs org.gnome.Connections; do
    test -s $theme/scalable/apps/$n.svg || fail "the Alder theme has no tile for $n"
    grep -aq "$n" $theme/icon-theme.cache || fail "the Alder cache does not list $n"
  done
  for n in org.gnome.Calculator org.gnome.Loupe org.gnome.DiskUtility org.gnome.Papers; do
    grep -qx "Icon=$n" /usr/share/applications/$n.desktop || fail "$n does not ask for the icon Alder draws"
  done
  grep -qx "Icon=gnome-online-accounts-gtk" /usr/share/applications/gnome-online-accounts-gtk.desktop \
    || fail "Online Accounts does not ask for the icon Alder draws"

  # The portal's windows ask for KDE's mark by name; the theme answers with a plain window tile (#1392).
  grep -qx "Icon=kde" /usr/share/applications/org.freedesktop.impl.portal.desktop.kde.desktop \
    || fail "the portal asks for another icon than the one Alder draws"
  test -s $theme/scalable/apps/kde.svg || fail "the Alder theme has no tile for the portal's windows"

  grep -qx "# icon_theme = \"Alder\"" /usr/share/alder/defaults/appearance.toml || fail "Alder is not the default icon theme"

  for f in /usr/share/applications/dev.alderlinux.*.desktop /usr/share/applications/systemsettings.desktop; do
    icon=$(sed -n "s/^Icon=//p" "$f" | head -n1)
    [[ -n "$icon" ]] || continue
    if [[ "$icon" == /* ]]; then test -e "$icon" || fail "$f: $icon is missing"
    else test -n "$(find $theme /usr/share/icons/hicolor \( -name "$icon.svg" -o -name "$icon.png" \) -print -quit)" || fail "$f: no icon called $icon"
    fi
  done
  grep -qm1 "^Icon=systemsettings$" /usr/share/applications/systemsettings.desktop || fail "System Settings does not ask for the Settings tile"

  test -s /usr/share/licenses/alder/LICENSE-Lucide.txt || fail "LICENSE-Lucide.txt is missing"
  rpm -q --qf "inherited: %{NAME} %{VERSION}: %{LICENSE}\n" adwaita-icon-theme breeze-icon-theme hicolor-icon-theme \
    || fail "an inherited icon theme is not installed"
'
echo "ok: the Alder icon theme is packaged, default and valid; both planted faults were refused"
