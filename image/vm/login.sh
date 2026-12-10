#!/usr/bin/env bash
# Drive the Plasma Login greeter through the QEMU monitor: pick "Alder" and log in as alder/alder.
# Only needed when autologin is off (the dev overlay turns it on).
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
M="socat - UNIX-CONNECT:$OUT/monitor.sock"
k(){ echo "sendkey $1" | $M >/dev/null; sleep 0.4; }
k ret            # wake the greeter
k tab; k tab; k tab; k tab; k spc; k down; k ret   # session combo -> Alder
for i in 1 2 3; do k shift-tab; done
for c in a l d e r; do k $c; done
k ret
