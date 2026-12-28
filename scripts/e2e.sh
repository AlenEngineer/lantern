#!/usr/bin/env bash
# Runs the real app on a script and screenshots both windows at each `shot NAME`.
#
#   scripts/isolated.sh --display headless --keep -- \
#       sh -c 'scripts/e2e.sh <script> "$ISOLATED_RUN/<outdir>"'
#
# It runs only inside scripts/isolated.sh (CONTRIBUTING.md, "Running Lantern
# off your desktop"), which owns the environment: the home, the headless
# sway with a stage output and a dashboard output, the sound and the bus.
# Each window gets an output, so the fullscreen stage can't hide the
# dashboard. A virtual mouse (scripts/e2e/mouse.py) is plugged in for the
# scripts' pointer commands. Writes <outdir>/NAME-stage.png,
# <outdir>/NAME-dashboard.png and <outdir>/app.log. The app reads
# scripts/e2e/config.toml unless LANTERN_CONFIG names another config. Plans
# are saved in a fresh <outdir>/data, or in E2E_DATA to share them between
# runs:
#
#   scripts/isolated.sh --display headless --keep -- sh -c \
#       'E2E_DATA=<the first run folder>/plans/data scripts/e2e.sh scripts/e2e/reopen.script "$ISOLATED_RUN/reopen"'
#
# These settings go inside the sh -c too: isolated.sh passes on only what it
# lists.
#
# E2E_NO_BUILD=1 runs the binary already built, without building it first.
# E2E_RECORD=1 grabs the stage's output all through the run into
# <outdir>/frames, to see what shows between two shots:
# scripts/e2e/black-frames.sh says where it went black. A grab every 150 ms
# or so: it catches a stretch of black, not a single black frame.
set -euo pipefail

if [[ $# -ne 2 ]]; then
    echo "usage: $0 <script> <outdir>" >&2
    exit 2
fi
# ISOLATED_COMMAND, which a shell that only sourced the run's env.sh lacks.
if [[ -z ${ISOLATED_COMMAND:-} || -z ${SWAYSOCK:-} ]]; then
    echo "$0 runs only inside scripts/isolated.sh --display headless; its header says how" >&2
    exit 1
fi
script=$(realpath "$1")
out=$(mkdir -p "$2" && realpath "$2")
repo=$(cd "$(dirname "$0")/.." && pwd)

# E2E_RELEASE=1 runs an optimized build, to check timings as users see them.
profile=debug
[[ -n ${E2E_RELEASE:-} ]] && profile=release
if [[ -z ${E2E_NO_BUILD:-} ]]; then
    available_mb=$(free -m | awk '/^Mem:/ {print $7}')
    if (( available_mb < 3072 )); then
        echo "only ${available_mb} MB of memory available, need 3 GB to build" >&2
        exit 1
    fi
    release=()
    [[ $profile == release ]] && release=(--release)
    cargo build "${release[@]}" --manifest-path "$repo/Cargo.toml" -p lantern-app -j 4
fi

rm -f "$out"/*.png "$out/app.log" "$out/windows.log"
if [[ -n ${E2E_DATA:-} ]]; then
    data=$(mkdir -p "$E2E_DATA" && realpath "$E2E_DATA")
else
    data=$out/data
    rm -rf "$data"
fi
# isolated.sh gives the dashboard a laptop-sized logical screen. A bigger
# E2E_DASHBOARD_SCALE makes it smaller, to check narrow layouts.
if [[ -n ${E2E_DASHBOARD_SCALE:-} ]]; then
    swaymsg "output HEADLESS-2 scale $E2E_DASHBOARD_SCALE" >/dev/null
fi
export E2E_OUT=$out E2E_STAGE_OUTPUT=HEADLESS-1 E2E_DASHBOARD_OUTPUT=HEADLESS-2
app=
mouse=
recorder=
# shellcheck disable=SC2329  # called by the trap below
cleanup() {
    [[ -n $app ]] && kill "$app" 2>/dev/null || true
    [[ -n $mouse ]] && kill "$mouse" 2>/dev/null || true
    [[ -n $recorder ]] && kill "$recorder" 2>/dev/null || true
}
trap cleanup EXIT
# Headless, sway has no mouse: one is plugged in, which the scripts'
# pointer commands move and press through its FIFO. It waits on the
# stage's output, where its hover can't take a drop from the dashboard.
rm -f "$out/mouse.fifo"
mkfifo "$out/mouse.fifo"
python3 "$repo/scripts/e2e/mouse.py" "$out/mouse.fifo" >"$out/mouse.log" 2>&1 &
mouse=$!
for _ in $(seq 50); do
    grep -q "plugged in" "$out/mouse.log" && break
    sleep 0.1
done
if ! grep -q "plugged in" "$out/mouse.log"; then
    echo "no mouse in sway; see $out/mouse.log" >&2
    exit 1
fi
layout=$(swaymsg -t get_tree | jq -r '"\(.rect.width) \(.rect.height)"')
echo "move 1 1 $layout" >"$out/mouse.fifo"
export E2E_MOUSE=$out/mouse.fifo
if [[ -n ${E2E_RECORD:-} ]]; then
    # Grabs as fast as grim makes them (about every 150 ms; scaled
    # down, it takes a second), each named by when it was taken.
    rm -rf "$out/frames"
    mkdir -p "$out/frames"
    bash -c 'while :; do
        grim -o "$1" -t jpeg -q 40 "$2/$(date +%s.%N).jpg" 2>/dev/null || sleep 0.05
    done' grab "$E2E_STAGE_OUTPUT" "$out/frames" &
    recorder=$!
fi

# When the app started, to line its log up with the grabs.
date +%s.%N >"$out/started"
LANTERN_CONFIG="${LANTERN_CONFIG:-$repo/scripts/e2e/config.toml}" \
    LANTERN_SCRIPT="$script" LANTERN_SHOT="$repo/scripts/e2e/shot.sh" XDG_DATA_HOME="$data" \
    timeout 600 "${CARGO_TARGET_DIR:-$repo/target}/$profile/lantern" 2>"$out/app.log" &
app=$!
status=0
wait "$app" || status=$?
app=
echo "app exited with status $status; log and shots in $out"
ls "$out"
exit "$status"
