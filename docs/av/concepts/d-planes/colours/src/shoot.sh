#!/bin/sh
# Render the sheets to PNG: KABL_BROWSER=/path/to/chrome SCRATCH=/some/dir ./shoot.sh C1-sound C1-roles compare
# Keep the SCRATCH path under about 55 characters: Chrome puts a socket in it and stops if the whole path is over 107.
: "${KABL_BROWSER:?set KABL_BROWSER to a Chrome or chrome-headless-shell binary}" "${SCRATCH:?set SCRATCH to a scratch directory}"
D=$(cd "$(dirname "$0")/.." && pwd) || exit 1
mkdir -p "$SCRATCH/tmp"
export TMPDIR="$SCRATCH/tmp" XDG_CACHE_HOME="$SCRATCH/cache" XDG_CONFIG_HOME="$SCRATCH/config"
for f in "$@"; do
  case $f in C2[abc]-roles) s=1440,1362 ;; *-roles) s=1440,1150 ;; *-perform) s=1280,800 ;; c2-compare) s=1920,1606 ;; compare) s=1920,1200 ;; *) s=1440,900 ;; esac
  systemd-run --user --scope --slice=kabl.slice -p MemoryMax=2G -q "$KABL_BROWSER" --headless --no-sandbox --disable-gpu --hide-scrollbars \
    --user-data-dir="$SCRATCH/profile" --disk-cache-dir="$SCRATCH/cache/chrome" --window-size=$s --run-all-compositor-stages-before-draw --virtual-time-budget=4000 --screenshot="$D/$f.png" "file://$D/$f.html" 2>/dev/null
done
