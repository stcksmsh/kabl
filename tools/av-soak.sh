#!/bin/sh
# Plays PIECE.kabl, or else patches/composition, in a kabl-ui built with `--features av` and prints
# how the sound did, with the picture off, on, or opened by the piece and killed twice. It sounds
# only on the silent sink `kabl_agents` and shows nothing: kabl's window is on a virtual display,
# and the picture is drawn by the GPU without a window.
#
#   tools/av-soak.sh off|on|opens SECONDS BIN_DIR OUT_DIR [PIECE.kabl]
#
# BIN_DIR holds release builds of kabl, kabl-ui and kabl-visual, copied out of target/ so that no
# other build replaces them. OUT_DIR must not exist yet; it gets kabl.pid, stats, metrics and the
# log. A run with `on` fails if the picture was not there from the start to the end. `opens` needs a
# piece with a picture side and at least 30 seconds: its picture is killed after a third of the
# time, comes back, is killed again after two thirds and stays off, or the run fails.
set -eu
[ $# -eq 4 ] || [ $# -eq 5 ] || { sed -n '2,13s/^# \{0,1\}//p' "$0" >&2; exit 2; }
mode=$1 secs=$2 bin=$(cd "$3" && pwd)
piece=${5:+$(realpath "$5")}
if [ "$mode" = opens ]; then
    # The last change of the side counts; what follows "inverse" is how to undo it.
    [ "$secs" -ge 30 ] && [ -n "$piece" ] && "$bin/kabl" cat "$piece" | grep '"face.picture_side"' |
        tail -n 1 | sed 's/"inverse".*//' | grep -q SetParam ||
        { echo "opens needs 30 seconds or more and a PIECE with a picture side" >&2; exit 2; }
fi
patch=$(cd "$(dirname "$0")/../patches/composition" && pwd)
pactl list short sinks | cut -f2 | grep -qx kabl_agents || { echo "no sink kabl_agents" >&2; exit 1; }
mkdir "$4"
out=$(cd "$4" && pwd)
if [ -z "$piece" ]; then
    piece=$out/composition.kabl
    "$bin/kabl" pack "$patch" "$piece"
fi

app=$bin/kabl-ui
picture="$bin/kabl-visual --headless --metrics $out/metrics"
case $mode in
    on) export KABL_AV="$picture" ;;
    # Set but empty: no picture with any piece.
    off) export KABL_AV= ;;
    opens)
        unset KABL_AV
        # The app starts the kabl-visual beside it without arguments, which would open a window.
        mkdir "$out/bin"
        app=$out/bin/kabl-ui
        cp "$bin/kabl-ui" "$app"
        printf '#!/bin/sh\nexec %s\n' "$picture" > "$out/bin/kabl-visual"
        chmod +x "$out/bin/kabl-visual"
        ;;
    *) echo "off, on or opens, not $mode" >&2; exit 2 ;;
esac
export PIPEWIRE_NODE=kabl_agents PULSE_SINK=kabl_agents
export KABL_CONFIG_DIR="$out/config" KABL_USER_DIR="$out/user" KABL_LOG_DIR="$out/log"
export KABL_STATS_FILE="$out/stats"

# Whether kabl-ui runs and is still ours: a child of our xvfb-run. No signal goes out without it,
# since the id of a process that has ended may belong to another one.
app_runs() {
    [ -s "$out/kabl.pid" ] || return 1
    pid=$(cat "$out/kabl.pid")
    [ "$(ps -o ppid= -p "$pid" | tr -d ' ')" = "$runner" ]
}
# Ends kabl-ui, which ends Xvfb and the picture. The loop is for a signal that comes before kabl-ui
# has started.
stop() {
    trap - EXIT
    trap '' INT TERM
    [ -z "$sleeper" ] || kill "$sleeper" 2> /dev/null || true
    [ -n "$runner" ] || return 0
    while kill -0 "$runner" 2> /dev/null && [ ! -s "$out/kabl.pid" ]; do
        sleep 0.1
    done
    if app_runs; then
        kill "$pid"
    fi
    wait "$runner" || true
    sleep 1
}
# The shell acts on a signal during `wait`, but not during a `sleep` in the foreground.
pause() {
    sleep "$1" &
    sleeper=$!
    wait "$sleeper"
    sleeper=
}
runner= sleeper=
trap stop EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

xvfb-run -a sh -c "echo \$\$ > '$out/kabl.pid'; exec '$app' \
    --patch '$piece' --rate 48000 --frames 256" > "$out/output" 2>&1 &
runner=$!
pause 5
app_runs || { echo "kabl-ui did not start" >&2; exit 1; }

# PipeWire names the program of a stream but not its process, so any other kabl-ui that plays
# elsewhere stops the run too; it would spoil the numbers anyway.
sink=$(pactl list short sinks | awk '$2 == "kabl_agents" { print $1 }')
on=$(pactl list sink-inputs | awk '
    $1 == "Sink:" { s = $2 }
    /node.name = "alsa_playback.kabl-ui"/ { print s }' | sort -u)
[ "$on" = "$sink" ] || { echo "the sound is on sink '$on', not on kabl_agents ($sink)" >&2; exit 1; }

# Kills the picture: the one kabl-visual that our kabl-ui has started and not yet reaped.
kill_picture() {
    app_runs || { echo "kabl-ui ended early" >&2; exit 1; }
    visual=$(pgrep -P "$pid" -x kabl-visual) || true
    case $visual in
        '' | *[!0-9]*) echo "not one picture to kill but: '$visual'" >&2; exit 1 ;;
    esac
    kill -9 "$visual"
}
if [ "$mode" = opens ]; then
    pause "$((secs / 3 - 5))"
    kill_picture
    pause "$((secs / 3))"
    kill_picture
    pause "$((secs - secs / 3 * 2))"
else
    pause "$((secs - 5))"
fi
app_runs || { echo "kabl-ui ended early" >&2; exit 1; }
echo "== picture $mode, $secs s: sound"
cat "$out/stats"
stop
if [ "$mode" != off ]; then
    starts=$(grep -c 'picture started:' "$out/log/kabl.log" || true)
    ends=$(grep -c 'the picture died\|the picture was closed' "$out/log/kabl.log" || true)
    echo "== picture: started $starts, ended $ends"
    cat "$out/metrics"
fi
if pgrep -f "$bin/kabl-visual"; then
    echo "kabl-visual is still running" >&2
    exit 1
fi
case "$mode ${starts-} ${ends-}" in
    "off  " | "on 1 0" | "opens 2 2") ;;
    *) echo "the picture did not run as it should" >&2; exit 1 ;;
esac
