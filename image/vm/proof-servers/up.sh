#!/usr/bin/env bash
# Starts the throwaway servers (see compose.yaml). The certificate is self-signed and kept in ./tls,
# which git ignores.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p tls
[ -f tls/cert.pem ] || openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj "/CN=10.0.2.2" \
  -addext "subjectAltName=IP:10.0.2.2" -keyout tls/key.pem -out tls/cert.pem 2>/dev/null
chmod 644 tls/*.pem
docker compose up -d
