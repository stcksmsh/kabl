#!/bin/sh
# Plays patches/composition in a kabl-ui built with `--features av` and prints how the sound did,
# with the picture off or on. It sounds only on the silent sink `kabl_agents` and shows nothing:
# kabl's window is on a virtual display, and the picture is drawn by the GPU without a window.
#
#   tools/av-soak.sh off|on SECONDS BIN_DIR OUT_DIR
#
# BIN_DIR holds release builds of kabl, kabl-ui and kabl-visual, copied out of target/ so that no
# other build replaces them. OUT_DIR must not exist yet; it gets kabl.pid, stats, metrics and the
# log.
set -eu
[ $# -eq 4 ] || { sed -n '2,10s/^# \{0,1\}//p' "$0" >&2; exit 2; }
mode=$1 secs=$2 bin=$(cd "$3" && pwd)
patch=$(cd "$(dirname "$0")/../patches/composition" && pwd)
pactl list short sinks | cut -f2 | grep -qx kabl_agents || { echo "no sink kabl_agents" >&2; exit 1; }
mkdir "$4"
out=$(cd "$4" && pwd)
"$bin/kabl" pack "$patch" "$out/composition.kabl"

unset KABL_AV
case $mode in
    on) export KABL_AV="$bin/kabl-visual --headless --metrics $out/metrics" ;;
    off) ;;
    *) echo "off or on, not $mode" >&2; exit 2 ;;
esac
export PIPEWIRE_NODE=kabl_agents PULSE_SINK=kabl_agents
export KABL_CONFIG_DIR="$out/config" KABL_USER_DIR="$out/user" KABL_LOG_DIR="$out/log"
export KABL_STATS_FILE="$out/stats"

# shellcheck disable=SC2016
xvfb-run -a sh -c 'echo $$ > "$1/kabl.pid"; exec "$2" --patch "$1/composition.kabl" --rate 48000 --frames 256' \
    sh "$out" "$bin/kabl-ui" > "$out/output" 2>&1 &
runner=$!
sleep 5
pid=$(cat "$out/kabl.pid")
trap 'kill "$pid" 2> /dev/null || true' EXIT

# PipeWire names the program of a stream but not its process, so any other kabl-ui that plays
# elsewhere stops the run too; it would spoil the numbers anyway.
sink=$(pactl list short sinks | awk '$2 == "kabl_agents" { print $1 }')
on=$(pactl list sink-inputs | awk '
    $1 == "Sink:" { s = $2 }
    /node.name = "alsa_playback.kabl-ui"/ { print s }' | sort -u)
[ "$on" = "$sink" ] || { echo "the sound is on sink '$on', not on kabl_agents ($sink)" >&2; exit 1; }

sleep "$((secs - 5))"
kill -0 "$pid" || { echo "kabl-ui ended early" >&2; exit 1; }
echo "== picture $mode, $secs s: sound"
cat "$out/stats"
kill "$pid"
wait "$runner" || true
sleep 1
if [ "$mode" = on ]; then
    echo "== picture"
    cat "$out/metrics"
fi
if pgrep -f "$bin/kabl-visual"; then
    echo "kabl-visual is still running" >&2
    exit 1
fi
