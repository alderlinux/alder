#!/bin/sh
mkdir -p "$XDG_CONFIG_HOME/alder"
echo "style = \"dark\"" > "$XDG_CONFIG_HOME/alder/appearance.toml"
exec /src/target/debug/alder-appearance serve
