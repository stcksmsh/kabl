#!/bin/sh
# Render mockups to PNG: KABL_BROWSER=/path/to/chrome-headless-shell SCRATCH=/some/dir ./shoot.sh P1-sound P1-picture compare
: "${KABL_BROWSER:?set KABL_BROWSER to a Chrome or chrome-headless-shell binary}" "${SCRATCH:?set SCRATCH to a scratch directory}"
D=$(cd "$(dirname "$0")/.." && pwd) || exit 1
mkdir -p "$SCRATCH/tmp"
export TMPDIR="$SCRATCH/tmp" XDG_CACHE_HOME="$SCRATCH/cache" XDG_CONFIG_HOME="$SCRATCH/config"
for f in "$@"; do
  s=1440,900
  systemd-run --user --scope --slice=kabl.slice -p MemoryMax=2G -q "$KABL_BROWSER" --headless --no-sandbox --disable-gpu --hide-scrollbars \
    --user-data-dir="$SCRATCH/profile" --window-size=$s --virtual-time-budget=2000 --screenshot="$D/$f.png" "file://$D/$f.html" 2>/dev/null
done
