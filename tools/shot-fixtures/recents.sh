#!/bin/sh
# Test fixture: three recent files for the app "rustc-ide".
mkdir -p "$XDG_DATA_HOME" /tmp/proj
for f in main.rs lib.rs Cargo.toml; do echo x > /tmp/proj/$f; done
{
echo '<?xml version="1.0" encoding="UTF-8"?>'
echo '<xbel version="1.0" xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks" xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info">'
n=0
for f in main.rs lib.rs Cargo.toml; do
  n=$((n+1))
  echo "<bookmark href=\"file:///tmp/proj/$f\" added=\"2026-12-12T10:0$n:00Z\" modified=\"2026-12-12T10:0$n:00Z\" visited=\"2026-12-12T10:0$n:00Z\"><info><metadata owner=\"http://freedesktop.org\"><mime:mime-type type=\"text/plain\"/><bookmark:applications><bookmark:application name=\"rustc-ide\" exec=\"rustc-ide %u\" modified=\"2026-12-12T10:0$n:00Z\" count=\"1\"/></bookmark:applications></metadata></info></bookmark>"
done
echo '</xbel>'
} > "$XDG_DATA_HOME/recently-used.xbel"
sleep 600
