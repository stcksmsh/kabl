#!/bin/sh
# Renders the mockups to PNG with a headless browser. Profile and cache stay in this folder and are removed.
cd "$(dirname "$0")" || exit 1
here=$(pwd)
python3 gen.py || exit 1
for f in ${*:-1-audio 2-video 3-link 4-perform 5-same-module 6-dense-kick}; do
  mkdir -p .prof; size=1440,900; [ "$f" = 4-perform ] && size=1280,800
  TMPDIR=.prof XDG_CACHE_HOME="$here/.prof" XDG_CONFIG_HOME="$here/.prof" \
  systemd-run --user --scope --quiet --slice=kabl.slice -p MemoryMax=2G \
    google-chrome --headless=new --disable-gpu --hide-scrollbars --no-first-run \
    --user-data-dir="$here/.prof" --window-size=$size --screenshot="$here/$f.png" "file://$here/$f.html" 2>&1 | grep -i fatal
done
rm -rf "$here/.prof" "$here/__pycache__"
ls -la "$here"
