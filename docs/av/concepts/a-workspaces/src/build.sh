#!/bin/bash
# Renders each page with src/*.js, saves the script-free DOM as ../N.html, then screenshots it to ../N.png.
cd "$(dirname "$0")"; S=$PWD; O=$(dirname $S); P=$O/.chrome
export HOME=$P XDG_CACHE_HOME=$P XDG_CONFIG_HOME=$P TMPDIR=.; mkdir -p $P; cd $P
C="systemd-run --user --scope --quiet --slice=kabl.slice -p MemoryMax=2G -p MemorySwapMax=0 google-chrome --headless=new --disable-gpu --no-first-run --disable-dev-shm-usage --hide-scrollbars --force-device-scale-factor=1 --user-data-dir=$P/p"
for n in ${@:-1-audio 2-video 3-link 3b-link-from-rack 4-perform}; do
 { echo "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>kabl</title><style>body{margin:0;background:#111214}svg{display:block}</style></head><body><div id=\"app\"></div><script>const VID='#F07BA6',PAGE='$n';let FACES,PATCH;"; cat $S/lib.js $S/main.js; echo "</script></body></html>"; } > $P/$n.html
 $C --virtual-time-budget=8000 --dump-dom file://$P/$n.html 2>$P/err.txt | python3 -c "import sys,re;print(re.sub(r'<script>.*?</script>','',sys.stdin.read(),flags=re.S))" > $O/$n.html
 sz=1440,900; [ $n = 4-perform ] && sz=1280,800
 $C --window-size=$sz --screenshot=$O/$n.png file://$O/$n.html 2>>$P/err.txt
 ls -la $O/$n.html $O/$n.png | awk '{print $5,$9}'
done
