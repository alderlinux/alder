#!/usr/bin/env bash
# Makes the key pair that signs Alder's out-of-tree kernel modules (NVIDIA, Broadcom wl) for
# Secure Boot. Run once, by the owner, on a trusted machine, NOT in CI and not in this repository:
#   image/kmods/make-signing-key.sh <empty-directory>
# It writes alder-kmod.key (PRIVATE: goes only into the repository secret below, then keep one
# offline backup) and alder-kmod.der (public: can be published).
#
# Then, in github.com/alderlinux/alder -> Settings -> Secrets and variables -> Actions, add:
#   ALDER_KMOD_KEY   the whole content of alder-kmod.key
#   ALDER_KMOD_CERT  the output of: base64 -w0 alder-kmod.der
# Pushes to main then sign with it, and image/check-kmods.sh --require-project-signature passes.
# Users enrol the public half once, see image/README.md, "Secure Boot".
set -euo pipefail
dir=${1:?usage: make-signing-key.sh <empty-directory>}
mkdir -p "$dir"; [ -z "$(ls -A "$dir")" ] || { echo "$dir is not empty" >&2; exit 1; }
umask 077
cat > "$dir/openssl.cnf" <<CNF
[ req ]
distinguished_name = dn
prompt = no
x509_extensions = ext
[ dn ]
CN = Alder Linux kernel module signing key
[ ext ]
basicConstraints = critical,CA:FALSE
keyUsage = digitalSignature
extendedKeyUsage = codeSigning,1.3.6.1.4.1.2312.16.1.2
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid
CNF
openssl req -new -x509 -newkey rsa:4096 -nodes -sha256 -days 7300 -config "$dir/openssl.cnf" \
  -keyout "$dir/alder-kmod.key" -out "$dir/alder-kmod.pem"
openssl x509 -in "$dir/alder-kmod.pem" -outform DER -out "$dir/alder-kmod.der"
rm "$dir/alder-kmod.pem" "$dir/openssl.cnf"
echo "wrote $dir/alder-kmod.key (secret) and $dir/alder-kmod.der (public)"
echo "ALDER_KMOD_CERT value:"; base64 -w0 "$dir/alder-kmod.der"; echo
