#!/usr/bin/env bash
# Run a command inside the VM's Alder session (as a transient user unit): app.sh konsole
exec "$(dirname "${BASH_SOURCE[0]}")/vmctl.sh" ssh "export XDG_RUNTIME_DIR=/run/user/1000; systemd-run --user --collect -q $*"
