#!/usr/bin/env bash
# usage: check-access.sh <release-image>     the access defaults of a release image (#1118)
#        check-access.sh --root <dir>        the same checks on an unpacked root file system
#        check-access.sh --selftest          synthetic negative controls, no image needed (CI)
# Fails if the image would give anyone a way in that the owner did not choose: a development or
# default account, a password on root, a key, autologin, an enabled remote-access or file-sharing
# unit, no firewall or one that lets more in, passwordless sudo, a polkit rule nobody reviewed, SELinux not enforcing, a guest control
# channel or an insecure registry. It reads files, so it sees what is enabled and installed, not
# what a boot makes of it; the boot evidence is docs/evidence/first-boot/access-defaults.md.
# Never attaches a network to the image.
set -euo pipefail

# What is checked is a root directory, so the same code runs on an image (mounted into a
# container) and on the synthetic roots of the self-test.
# Files under the given paths that match; no match and missing paths are not errors.
scan() { local re=$1; shift; grep -rEls -- "$re" "$@" 2>/dev/null || true; }

check_root() {
  local R=$1 fail=0 f
  bad() { echo "access check: $*" >&2; fail=1; }

  # 1. Enabled units: remote access, remote desktop, file sharing, guest agents, development units.
  #    Samba and wsdd start on demand through alder-sharing (they are never enabled).
  local deny='^(sshd|sshd-keygen@?.*|sshd@.*|ssh|telnet.*|rsh.*|rlogin.*|vsftpd|proftpd|tftp.*|smb|nmb|winbind|wsdd|cockpit.*|xrdp.*|krfb.*|krdp.*|vnc.*|x11vnc.*|tigervnc.*|gnome-remote-desktop.*|nfs-server|rpcbind|qemu-guest-agent|spice-vdagentd?|vmtoolsd|alder-dev.*)\.(service|socket)$'
  while IFS= read -r f; do
    [[ ${f##*/} =~ $deny ]] && bad "enabled unit ${f#"$R"} (remote access, sharing or development)"
  done < <(find "$R/etc/systemd/system" "$R/usr/lib/systemd/system" \( -type l -o -type f \) -path '*.wants/*' 2>/dev/null)

  # 2. Accounts: root only, with no usable password. A development account has a login shell or a uid >= 1000.
  if [ -f "$R/etc/passwd" ]; then
    while IFS=: read -r name _ uid _ _ _ shell; do
      [ "$name" = root ] && continue
      if [ "$uid" -ge 1000 ] && [ "$uid" -lt 65534 ]; then bad "account $name has uid $uid"
      elif [[ $shell != */nologin && $shell != */false && $shell != */sync && $shell != */shutdown && $shell != */halt && -n $shell ]]; then
        bad "system account $name has a login shell ($shell)"
      fi
    done < "$R/etc/passwd"
  fi
  if [ -f "$R/etc/shadow" ]; then
    while IFS=: read -r name hash _; do
      case $hash in ''|'*'*|'!'*) ;; *) bad "account $name has a password hash or an empty password in /etc/shadow" ;; esac
      [ -z "$hash" ] && bad "account $name has an empty password"
    done < "$R/etc/shadow"
  fi

  # 3. Keys: nothing that logs in, nothing that is a shared host identity.
  while IFS= read -r f; do bad "key material ${f#"$R"}"; done < <(
    find "$R/root" "$R/home" "$R/var/home" "$R/etc/skel" "$R/etc/ssh" \( -name 'authorized_keys*' -o -name 'id_*' -o -name 'ssh_host_*_key' -o -name '*.pem' \) 2>/dev/null)
  while IFS= read -r f; do bad "private key in ${f#"$R"}"; done < <(scan 'BEGIN [A-Z ]*PRIVATE KEY' "$R/root" "$R/home" "$R/var/home" "$R/etc/skel" "$R/etc/ssh" "$R/etc/alder")

  # 4. sudo: the wheel group asks for a password.
  while IFS= read -r f; do bad "passwordless sudo in ${f#"$R"}"; done < <(
    scan '^[^#]*(NOPASSWD|!authenticate)' "$R/etc/sudoers" "$R/etc/sudoers.d" "$R/usr/etc/sudoers" "$R/usr/etc/sudoers.d")

  # 5. polkit: only the rules reviewed on 21 December 2026 (all Fedora's; Alder adds none). A new rule
  #    file fails until it is read and named here. firewalld's `.rules.choice` is not loaded by polkit; linking
  #    it as `.rules` (wheel edits the firewall without a password, the desktop variants) fails here. `empower` is a group that may do anything: no members.
  local known=' 10-systemd-logind-root-ignore-inhibitors.rules.example 11-fedora-kde-policy.rules 50-default.rules empower.rules org.freedesktop.Flatpak.rules org.freedesktop.GeoClue2.rules org.freedesktop.NetworkManager.rules org.freedesktop.fwupd.rules 49-polkit-pkla-compat.rules org.gtk.vfs.file-operations.rules org.freedesktop.upower.rules sssd-realmd.rules sssd-pcsc.rules org.fedoraproject.FirewallD1.desktop.rules.choice '
  while IFS= read -r f; do
    [[ $known == *" ${f##*/} "* ]] || bad "polkit rule ${f#"$R"} has not been reviewed (add it to check-access.sh once read)"
  done < <(find "$R/etc/polkit-1/rules.d" "$R/usr/share/polkit-1/rules.d" "$R/usr/etc/polkit-1/rules.d" \( -type f -o -type l \) 2>/dev/null)
  for f in "$R"/etc/polkit-1/localauthority/*/*.pkla; do [ -e "$f" ] && bad "polkit .pkla file ${f#"$R"}"; done
  grep -E '^empower:[^:]*:[^:]*:.+' "$R/etc/group" 2>/dev/null | grep . >/dev/null && bad "the empower group has members"

  # 6. Autologin: the login manager and the console.
  while IFS= read -r f; do bad "autologin set in ${f#"$R"}"; done < <(
    for g in $(scan '^\s*(User|Session|Relogin)\s*=' "$R/etc/plasmalogin.conf" "$R/etc/plasmalogin.conf.d" "$R/usr/lib/plasmalogin/conf.d" "$R/etc/sddm.conf" "$R/etc/sddm.conf.d"); do
      awk '/^\[/{s=$0} s=="[Autologin]" && /^[ \t]*(User|Session)[ \t]*=[ \t]*[^ \t]/ {f=1} s=="[Autologin]" && /^[ \t]*Relogin[ \t]*=[ \t]*true/ {f=1} END{exit !f}' "$g" && echo "$g"
    done
    scan 'autologin' "$R/etc/systemd/system" "$R/usr/lib/systemd/system" "$R/etc/gdm")

  # 7. SELinux: enforcing, and nothing on the kernel command line that says otherwise.
  grep -qE '^SELINUX=enforcing$' "$R/etc/selinux/config" 2>/dev/null || bad "/etc/selinux/config is not SELINUX=enforcing"
  while IFS= read -r f; do bad "kernel argument weakens SELinux in ${f#"$R"}"; done < <(scan '(enforcing=0|selinux=0)' "$R/usr/lib/bootc/kargs.d" "$R/etc/bootc")

  # 8. Guest control channels and an insecure registry (what the development overlay adds).
  for f in usr/bin/qemu-ga usr/bin/spice-vdagent usr/sbin/vmtoolsd usr/bin/vmtoolsd; do [ -e "$R/$f" ] && bad "guest agent /$f is installed"; done
  while IFS= read -r f; do bad "insecure or development registry in ${f#"$R"}"; done < <(scan '^[^#]*(10\.0\.2\.2|insecure *= *true|localhost:5000)' "$R/etc/containers" "$R/usr/share/containers" "$R/etc/bootc")

  # 9. The firewall (#1257): installed, enabled, new networks land in `public`, and no zone a person
  #    would pick opens more than it should. Samba and wsdd are opened at run time, by alder-sharing,
  #    never here. /etc wins over /usr/lib, as firewalld reads them.
  [ -e "$R/usr/sbin/firewalld" ] || bad "no host firewall: firewalld is not installed"
  [ -n "$(find "$R/etc/systemd/system" "$R/usr/lib/systemd/system" -path '*.wants/firewalld.service' 2>/dev/null)" ] || bad "firewalld is not enabled"
  grep -qx 'DefaultZone=public' "$R/etc/firewalld/firewalld.conf" 2>/dev/null || bad "firewalld's default zone is not public"
  local z x allowed
  for z in public home work; do
    x="$R/etc/firewalld/zones/$z.xml"; [ -f "$x" ] || x="$R/usr/lib/firewalld/zones/$z.xml"
    [ -f "$x" ] || { bad "firewalld zone $z is missing"; continue; }
    allowed=' ssh dhcpv6-client '; [ "$z" = public ] || allowed+='mdns '
    for f in $(grep -o '<service name="[^"]*"' "$x" | cut -d'"' -f2); do
      [[ $allowed == *" $f "* ]] || bad "firewalld zone $z opens $f"
    done
    ! grep -qE '<(port|source-port|protocol|forward-port|rule|source|interface)[ />]|target=' "$x" || bad "firewalld zone $z has a port, rule, source or target of its own"
  done
  for f in "$R"/etc/firewalld/direct.xml "$R"/etc/firewalld/policies/*.xml; do [ -e "$f" ] && bad "firewall rule outside the zones: ${f#"$R"}"; done
  return "$fail"
}

selftest() {
  local t; t=$(mktemp -d); trap 'rm -rf "$t"' RETURN
  local c="$t/clean"
  mkdir -p "$c"/etc/{systemd/system/multi-user.target.wants,selinux,sudoers.d,polkit-1/rules.d,plasmalogin.conf.d,containers} "$c"/usr/lib/systemd/system "$c"/usr/share/polkit-1/rules.d "$c"/etc/ssh "$c"/root
  : > "$c/etc/systemd/system/multi-user.target.wants/NetworkManager.service"
  : > "$c/etc/systemd/system/multi-user.target.wants/cups-browsed.service"
  printf 'root:x:0:0:Super User:/root:/bin/bash\nnobody:x:65534:65534:Kernel Overflow User:/:/sbin/nologin\nwsdd:x:960:960::/:/sbin/nologin\n' > "$c/etc/passwd"
  printf 'root:*:20000:0:99999:7:::\nwsdd:!*:20000::::::\n' > "$c/etc/shadow"
  printf 'wheel:x:10:\nempower:x:985:\n' > "$c/etc/group"
  printf 'Defaults env_reset\nroot ALL=(ALL) ALL\n%%wheel ALL=(ALL) ALL\n' > "$c/etc/sudoers"
  printf 'SELINUX=enforcing\nSELINUXTYPE=targeted\n' > "$c/etc/selinux/config"
  : > "$c/usr/share/polkit-1/rules.d/50-default.rules"
  printf '[Autologin]\n#User=\n#Session=\n\n[Users]\n#RememberLastUser=true\n' > "$c/etc/plasmalogin.conf"
  printf '[[registry]]\nlocation = "ghcr.io/alderlinux/alder"\n' > "$c/etc/containers/registries.conf"
  mkdir -p "$c"/usr/sbin "$c"/etc/firewalld "$c"/usr/lib/firewalld/zones
  : > "$c/usr/sbin/firewalld"
  : > "$c/etc/systemd/system/multi-user.target.wants/firewalld.service"
  echo 'DefaultZone=public' > "$c/etc/firewalld/firewalld.conf"
  # The zones the image ships: the self-test judges the real files.
  cp "$(dirname "${BASH_SOURCE[0]}")"/rootfs/usr/lib/firewalld/zones/*.xml "$c/usr/lib/firewalld/zones/"
  check_root "$c" 2>/dev/null || { echo "selftest: the clean root fails" >&2; check_root "$c" >&2 || true; return 1; }

  local n=0 failed=0
  control() {  # control <name> <shell snippet mutating $r>
    local r="$t/c$((++n))"; cp -a "$c" "$r"; ( cd "$r" && eval "$2" ) || { echo "selftest: control '$1' did not apply" >&2; failed=1; return; }
    if check_root "$r" >/dev/null 2>&1; then echo "selftest: control '$1' was NOT caught" >&2; failed=1; fi
  }
  control 'sshd enabled' ': > etc/systemd/system/multi-user.target.wants/sshd.service'
  control 'sshd socket enabled' ': > etc/systemd/system/multi-user.target.wants/sshd.socket'
  control 'smb enabled' ': > etc/systemd/system/multi-user.target.wants/smb.service'
  control 'rdp enabled' ': > etc/systemd/system/multi-user.target.wants/krfb.service'
  control 'dev unit' ': > etc/systemd/system/multi-user.target.wants/alder-dev-ssh.service'
  control 'dev account (uid)' 'echo alder:x:1000:1000::/home/alder:/bin/bash >> etc/passwd'
  control 'system account with shell' 'echo svc:x:990:990::/:/bin/bash >> etc/passwd'
  control 'root password hash' 'sed -i "s/^root:\*/root:\$y\$j9T\$abc\$def/" etc/shadow'
  control 'empty password' 'echo "alder::20000:0:99999:7:::" >> etc/shadow'
  control 'authorized key' 'mkdir -p root/.ssh && echo "ssh-ed25519 AAAA test" > root/.ssh/authorized_keys'
  control 'baked host key' 'echo x > etc/ssh/ssh_host_ed25519_key'
  control 'private key' 'printf -- "-----BEGIN OPENSSH PRIVATE KEY-----\n" > root/k'
  control 'NOPASSWD sudo' 'echo "%wheel ALL=(ALL) NOPASSWD: ALL" > etc/sudoers.d/10-wheel'
  control 'unreviewed polkit rule' 'echo "polkit.addRule(function(a,s){return polkit.Result.YES;});" > etc/polkit-1/rules.d/90-alder.rules'
  control 'linked polkit rule' 'ln -s x.choice usr/share/polkit-1/rules.d/org.fedoraproject.FirewallD1.rules'
  control 'empower member' 'sed -i "s/^empower:x:985:/empower:x:985:alder/" etc/group'
  control 'plasmalogin autologin' 'printf "[Autologin]\nUser=alder\nSession=alder\n" > etc/plasmalogin.conf.d/10-auto.conf'
  control 'getty autologin' 'mkdir -p etc/systemd/system/getty@tty1.service.d && echo "ExecStart=-/sbin/agetty --autologin alder" > etc/systemd/system/getty@tty1.service.d/a.conf'
  control 'selinux permissive' 'sed -i s/enforcing/permissive/ etc/selinux/config'
  control 'selinux kernel arg' 'mkdir -p usr/lib/bootc/kargs.d && echo "kargs = [\"enforcing=0\"]" > usr/lib/bootc/kargs.d/00.toml'
  control 'qemu guest agent' 'mkdir -p usr/bin && : > usr/bin/qemu-ga'
  control 'insecure registry' 'echo "location = \"10.0.2.2:5000\"" >> etc/containers/registries.conf'
  control 'no firewall' 'rm usr/sbin/firewalld'
  control 'firewall not enabled' 'rm etc/systemd/system/multi-user.target.wants/firewalld.service'
  control 'permissive default zone' 'echo DefaultZone=trusted > etc/firewalld/firewalld.conf'
  control 'samba on public' 'sed -i "s|<forward/>|<service name=\"samba\"/>|" usr/lib/firewalld/zones/public.xml'
  control 'mdns on public' 'sed -i "s|<forward/>|<service name=\"mdns\"/>|" usr/lib/firewalld/zones/public.xml'
  control 'samba always on home' 'sed -i "s|<forward/>|<service name=\"samba\"/>|" usr/lib/firewalld/zones/home.xml'
  control 'open port range' 'sed -i "s|<forward/>|<port port=\"1025-65535\" protocol=\"tcp\"/>|" usr/lib/firewalld/zones/public.xml'
  control 'accept target in /etc' 'mkdir -p etc/firewalld/zones && echo "<zone target=\"ACCEPT\"></zone>" > etc/firewalld/zones/public.xml'
  [ "$failed" = 0 ] && echo "ok: the clean root passes and all $n negative controls are caught"
  return "$failed"
}

case ${1:-} in
  --selftest) selftest ;;
  --root) check_root "${2:?usage: check-access.sh --root <dir>}" && echo "ok: access defaults of $2" ;;
  ''|-*) echo "usage: check-access.sh <image> | --root <dir> | --selftest" >&2; exit 2 ;;
  *)
    # Run the same checks inside the image, with no network, reading it from the root.
    img=$1
    here=$(readlink -f "${BASH_SOURCE[0]}")
    podman run --rm --network=none -v "$here:/check-access.sh:ro,Z" "$img" bash /check-access.sh --root / ;;
esac
