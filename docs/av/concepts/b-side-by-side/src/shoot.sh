#!/bin/sh
# Render the named mockups to PNG with headless Chrome. The browser profile stays in ../.chrome; delete it when done.
cd "$(dirname "$0")/.." || exit 1
D=$PWD
mkdir -p "$D/.chrome/tmp"
export TMPDIR="$D/.chrome/tmp" XDG_CACHE_HOME="$D/.chrome/cache" XDG_CONFIG_HOME="$D/.chrome/config"
for f in "$@"; do
  case $f in 4-*|6-*) s=1280,800;; *) s=1440,900;; esac
  systemd-run --user --scope --slice=kabl.slice -p MemoryMax=2G -q /home/stcksmsh/.cache/ms-playwright/chromium_headless_shell-1243/chrome-headless-shell-linux64/chrome-headless-shell --no-sandbox --disable-gpu --hide-scrollbars \
    --user-data-dir="$D/.chrome/profile" --window-size=$s --virtual-time-budget=2000 --screenshot="$D/$f.png" "file://$D/$f.html"
done
