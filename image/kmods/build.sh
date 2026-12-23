#!/usr/bin/bash
# Builds the out-of-tree kernel modules Alder ships, against the exact kernel of this image, and
# leaves signed RPMs in /out/rpms. Runs only in the `kmods` stage of image/Containerfile.
#   nvidia   NVIDIA's open GPU kernel modules (Turing and newer), from negativo17's nvidia-kmod
#   wl       Broadcom's proprietary Wi-Fi driver, from RPM Fusion's wl-kmod
# Secure Boot: every .ko is signed with the key mounted at /run/secrets/alder_kmod_key (certificate
# at /run/secrets/alder_kmod_cert). Without them the modules are signed with a throwaway key made
# for this build, so they load with Secure Boot off and `modinfo` shows who signed them; the
# image check (image/check-kmods.sh) says which of the two happened.
set -euo pipefail

kver=$(rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}' kernel-core)
echo "kmods: building for kernel $kver"

# negativo17's files, fetched and checked by the negativo17 stage (image/negativo17/fetch.sh).
printf '%s\n' '[alder-negativo17]' 'name=negativo17, pinned' 'baseurl=file:///opt/negativo17/rpms' \
  'gpgcheck=1' 'gpgkey=file:///opt/negativo17/RPM-GPG-KEY-slaanesh' 'priority=50' \
  > /etc/yum.repos.d/alder-negativo17.repo
fedora=$(rpm -E %fedora)
dnf -y install \
  "https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-$fedora.noarch.rpm" >/dev/null
dnf -y install rpm-build kmodtool kernel-rpm-macros "kernel-devel-$kver" gcc gcc-c++ make \
  elfutils-libelf-devel openssl xz perl-interpreter dnf5-plugins 2>&1 | tail -3

key=/run/secrets/alder_kmod_key cert=/run/secrets/alder_kmod_cert
if [ -s "$key" ] && [ -s "$cert" ]; then
  echo "kmods: signing with the project key (alder_kmod_key)"
  signing=project
else
  echo "kmods: NO signing secret; signing with a throwaway key. Secure Boot machines cannot load these." >&2
  key=/tmp/throwaway.key cert=/tmp/throwaway.der
  openssl req -new -x509 -newkey rsa:2048 -nodes -days 30 -sha256 -outform DER \
    -subj "/CN=Alder throwaway kmod key (unsigned build)/" -keyout "$key" -out "$cert" 2>/dev/null
  signing=throwaway
fi
mkdir -p /out/rpms /out/secureboot
echo "$signing" > /out/signing
if [ "$signing" = project ]; then install -m 0644 "$cert" /out/secureboot/alder-kmod.der; fi

build() { # build <srpm-name> <repo>
  local dir=/tmp/src-$1; mkdir -p "$dir"
  if [ "$2" = pinned ]; then
    cp /opt/negativo17/srpms/"$1"-[0-9]*.src.rpm "$dir"/
  else
    ( cd "$dir" && for try in 1 2 3; do dnf -y download --source --repo "$2" "$1" && break; sleep 5; done; ls ./*.src.rpm )
  fi
  dnf -y builddep --skip-unavailable "$dir"/*.src.rpm 2>&1 | tail -1
  local srpm; srpm=$(cd "$dir" && ls ./*.src.rpm)
  rpmbuild --rebuild --nodeps "$dir"/*.src.rpm --define "_topdir /tmp/rpmbuild" --target "$(uname -m)" \
    --define "kernels $kver" --define "_rpmdir /out/rpms" \
    --define "_kmodtool_signmodules_privkey $key" --define "_kmodtool_signmodules_pubkey $cert" \
    || mismatch "${srpm#./}"
  # rpmbuild can succeed and leave no module for this kernel.
  compgen -G "/out/rpms/*/kmod-${1%-kmod}-$kver-*.rpm" >/dev/null || mismatch "${srpm#./}"
}
mismatch() {
  echo "kmods: ERROR: $1 does not build for the base image's kernel $kver (the compiler's output is above)." >&2
  echo "kmods: the driver does not match the kernel: take a driver that supports it (for NVIDIA, image/negativo17/update.sh) or hold the base image." >&2
  exit 1
}
build nvidia-kmod pinned
build wl-kmod rpmfusion-nonfree-source

find /out/rpms -name '*.rpm' | sort
rm -rf /out/rpms/*/*debug* 2>/dev/null || true
