#!/usr/bin/env bash
# Inner loop only: copy freshly built binaries into the running VM's /usr (a transient usr-overlay,
# discarded on reboot), restart their units and show the log. The gates are proven from a built image.
#   deploy-bin.sh alder-taskbar [alder-notifyd ...]
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
for bin in "$@"; do
  scp -q "${SSH_OPTS[@]}" -P "$PORT" "$REPO/target/release/$bin" alder@127.0.0.1:/tmp/$bin
  "$VM_DIR/vmctl.sh" sudo "sh -c 'mount | grep -q \"overlay on /usr \" || bootc usr-overlay; install -m755 /tmp/$bin /usr/libexec/$bin'"
  "$VM_DIR/vmctl.sh" ssh "export XDG_RUNTIME_DIR=/run/user/1000; systemctl --user restart $bin; sleep 3; journalctl --user -b --no-pager -u $bin -n 8 -o cat"
done
