#!/usr/bin/env bash
# Runs a command cut off from your desktop and your own Lantern, then proves it was.
#
#   scripts/isolated.sh [--display headless|none] [--keep] -- <command...>
#
#   scripts/isolated.sh -- cargo test -p lantern-app
#   scripts/isolated.sh --keep -- sh -c \
#       'E2E_COMPOSITOR=sway scripts/e2e.sh scripts/e2e/show.script "$ISOLATED_RUN/e2e"'
#   scripts/isolated.sh --display headless -- \
#       sh -c 'target/debug/lantern 2>"$ISOLATED_RUN/app.log"'
#   scripts/isolated.sh --display headless -- bash    # a shell to drive the app from
#
# Lantern reaches your desktop through what its environment hands it. Here
# the command gets its own:
#
# - run folder, ~/.cache/lantern-isolated/<id> (never /tmp: it is RAM),
#   named in $ISOLATED_RUN, with a fresh HOME and XDG_* folders in it: the
#   usual folders, and your GStreamer registry (making it again takes 10 s).
#   Cargo and rustup keep their homes, so `cargo test` runs.
# - session bus, one that isn't there: DBUS_SESSION_BUS_ADDRESS names a
#   path that doesn't exist. Unset isn't enough: zbus then falls back to
#   $XDG_RUNTIME_DIR/bus, yours.
# - sound output, a null sink in PULSE_SINK: nothing plays on your speakers.
# - display. --display none, the default, for tests: none at all.
#   WAYLAND_DISPLAY names a socket that doesn't exist, since a client with
#   it unset tries wayland-0. --display headless: a headless sway, started
#   as scripts/e2e.sh does, with a stage output and a dashboard output, in
#   WAYLAND_DISPLAY and SWAYSOCK. Nothing shows on your screen. It refuses
#   to run while WAYLAND_DISPLAY would still be yours.
#
# HYPRLAND_INSTANCE_SIGNATURE, SWAYSOCK and DISPLAY are unset, so it talks to
# no Hyprland, sway or X server of yours. After the command, the proof, which
# fails the run when it doesn't hold:
#
# - your ~/.config/lantern, ~/.local/share/lantern and ~/.cache/lantern list
#   the same files, sizes and mtimes as before. A Lantern of yours running
#   meanwhile, or anything else writing there, changes them too.
# - no app.log in the run folder says the app reached a session bus. The app
#   logs the outcome once, the first time it asks (`desktop: no session bus`
#   or `desktop: on a session bus`): when the projector is first in use,
#   stage window open or not. A log whose stage opened with neither line,
#   from a build older than that line, fails too. Write the app's log there
#   to have it checked, as above.
# - nothing the command started is left running: what is gets TERM, and
#   KILL 3 s later, before the proof. What you start from a shell that
#   sourced env.sh is yours, and left alone.
#
# $ISOLATED_RUN/env.sh sets the same environment in another shell: to drive
# the app with wtype, swaymsg or grim while the command runs, as the
# run-lantern skill does. Sourced, it hides your gh login and your desktop's
# bus, so run those outside it.
#
# Then the sway and the sink go, and so does the run folder unless --keep is
# given or something failed: then it stays, and its path is printed. Exits
# with the command's status, or 3 if the proof failed.
#
# Needs GNU coreutils 8.31 or later, for `env --default-signal`.
set -euo pipefail

usage() {
    echo "usage: $0 [--display headless|none] [--keep] -- <command...>" >&2
    exit 2
}
display=none
keep=
while [[ $# -gt 0 && $1 != -- ]]; do
    case $1 in
    --display)
        [[ $# -ge 2 ]] || usage
        display=$2
        shift 2
        ;;
    --keep)
        keep=1
        shift
        ;;
    -h | --help)
        sed -n '2,/^set -euo/{/^set/d;s/^# \{0,1\}//;p}' "$0"
        exit 0
        ;;
    *) usage ;;
    esac
done
[[ $# -ge 2 && $display =~ ^(headless|none)$ ]] || usage
shift

# Asked of env itself, before anything is made: a version number says nothing
# about an env that isn't GNU's.
if ! env --default-signal=INT,QUIT true 2>/dev/null; then
    echo "isolated: needs GNU coreutils 8.31 or later, for \`env --default-signal\`;" \
        "this env is: $(env --version 2>/dev/null | head -n 1 || true)" >&2
    exit 1
fi

runtime=${XDG_RUNTIME_DIR:-/run/user/$UID}
cache=${XDG_CACHE_HOME:-$HOME/.cache}
# Your own Lantern folders: where the app writes when nothing stops it.
mine=("${XDG_CONFIG_HOME:-$HOME/.config}/lantern" "${XDG_DATA_HOME:-$HOME/.local/share}/lantern"
    "$cache/lantern")

# Every file and folder in yours, with its size and mtime.
listing() {
    local dir
    for dir in "${mine[@]}"; do
        if [[ -e $dir ]]; then
            find "$dir" -printf '%p %s %T@\n' || true
        else
            echo "$dir: none"
        fi
    done | LC_ALL=C sort
}

mkdir -p "$HOME/.cache/lantern-isolated"
run=$(mktemp -d "$HOME/.cache/lantern-isolated/$(date +%Y%m%d-%H%M%S)-XXXX")
listing >"$run/before"

sink=lantern-isolated-${run##*/}
module=
sway=
# shellcheck disable=SC2329  # called by the trap below
cleanup() {
    local status=$?
    if [[ -n $sway ]]; then
        kill "$sway" 2>/dev/null || true
        wait "$sway" 2>/dev/null || true
    fi
    if [[ -n $module ]]; then
        # A stream still on the sink moves to your speakers as it goes: muted first.
        local id stream
        id=$(pactl list short sinks | awk -v name="$sink" '$2 == name { print $1 }') || true
        for stream in $(pactl list short sink-inputs | awk -v id="$id" '$2 == id { print $1 }'); do
            echo "isolated: stream $stream outlived the command; muted before its sink goes" >&2
            pactl set-sink-input-mute "$stream" 1 || true
        done
        pactl unload-module "$module" || true
    fi
    if [[ -n $keep || $status -ne 0 ]]; then
        echo "isolated: kept $run" >&2
    else
        rm -rf "$run"
    fi
}
trap cleanup EXIT

home=$run/home
mkdir -p "$home"/{Documents,Downloads,Music,Pictures,Videos,.config,.local/share,.local/state} \
    "$home/.cache/gstreamer-1.0"
for registry in "$cache"/gstreamer-1.0/registry.*.bin; do
    if [[ -f $registry ]]; then cp "$registry" "$home/.cache/gstreamer-1.0/"; fi
done

if ! module=$(pactl load-module module-null-sink "sink_name=$sink" \
    "sink_properties=device.description=$sink"); then
    echo "isolated: no null sink to keep the sound off your speakers; not running" >&2
    exit 1
fi

isolated=(-u HYPRLAND_INSTANCE_SIGNATURE -u SWAYSOCK -u DISPLAY -u WAYLAND_DISPLAY
    HOME="$home" XDG_CONFIG_HOME="$home/.config" XDG_DATA_HOME="$home/.local/share"
    XDG_CACHE_HOME="$home/.cache" XDG_STATE_HOME="$home/.local/state"
    CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
    DBUS_SESSION_BUS_ADDRESS="unix:path=$run/no-bus" PULSE_SINK="$sink" ISOLATED_RUN="$run")

wayland=$run/no-display
if [[ $display == headless ]]; then
    # sway runs the exec line once its Wayland socket is up, and says which it is.
    cat >"$run/sway.conf" <<CONF
output HEADLESS-1 mode 1920x1080 position 0 0
output HEADLESS-2 mode 1920x1080 position 1920 0 scale 1.5
workspace stage output HEADLESS-1
workspace dashboard output HEADLESS-2
default_border none
default_floating_border none
focus_follows_mouse no
mouse_warping none
xwayland disable
exec echo "\$WAYLAND_DISPLAY" >"$run/display"
CONF
    env "${isolated[@]}" WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=2 WLR_LIBINPUT_NO_DEVICES=1 \
        sway -c "$run/sway.conf" >"$run/sway.log" 2>&1 &
    sway=$!
    swaysock=$runtime/sway-ipc.$UID.$sway.sock
    for _ in $(seq 100); do
        [[ -S $swaysock && -s $run/display ]] && break
        kill -0 "$sway" 2>/dev/null || break
        sleep 0.1
    done
    if [[ ! -S $swaysock || ! -s $run/display ]]; then
        echo "isolated: sway didn't start; see $run/sway.log" >&2
        exit 1
    fi
    wayland=$(<"$run/display")
    # New windows open on the dashboard's output, as in scripts/e2e.sh.
    swaymsg -s "$swaysock" 'workspace dashboard' >/dev/null
    isolated+=(SWAYSOCK="$swaysock")
fi
isolated+=(WAYLAND_DISPLAY="$wayland")

# The socket a Wayland client connects to for the display $1.
socket() { if [[ $1 == /* ]]; then echo "$1"; else echo "$runtime/$1"; fi; }
if [[ -n ${WAYLAND_DISPLAY:-} && $(socket "$wayland") -ef $(socket "$WAYLAND_DISPLAY") ]]; then
    echo "isolated: WAYLAND_DISPLAY would still be yours ($WAYLAND_DISPLAY); not running" >&2
    exit 1
fi

# The same environment for other shells, to drive a command left running (see the header).
for setting in "${isolated[@]}"; do
    case $setting in
    -u) ;;
    *=*) printf 'export %s=%q\n' "${setting%%=*}" "${setting#*=}" ;;
    *) printf 'unset %s\n' "$setting" ;;
    esac
done >"$run/env.sh"

echo "isolated: in $run, display $display ($wayland), sound to $sink" >&2
# A signal to this script ends the command, and the proof still runs. The
# command runs in the background, so the trap can pass the signal on, but
# with Ctrl-C and its input as in the foreground: bash would have it ignore
# SIGINT and SIGQUIT, and everything it starts would inherit that.
env --default-signal=INT,QUIT "${isolated[@]}" ISOLATED_COMMAND="$run" "$@" <&0 &
child=$!
trap 'kill -TERM "$child" 2>/dev/null || true' HUP INT TERM
status=0
while true; do
    wait "$child" && status=0 || status=$?
    # wait returns early when a trapped signal arrives; the child may still be running.
    kill -0 "$child" 2>/dev/null || break
done
trap : HUP INT TERM # the proof runs to its end

# What the command started and left running would go on in the run's
# environment after its sink and sway go, so it is stopped before the proof:
# every process carrying ISOLATED_COMMAND, which only the command gets (not
# env.sh, so what you start from a shell that sourced it is left alone).
left() {
    local environ pid
    for environ in /proc/[0-9]*/environ; do
        pid=${environ#/proc/}
        pid=${pid%/environ}
        grep -qzxF "ISOLATED_COMMAND=$run" "$environ" 2>/dev/null && echo "$pid"
    done
    return 0
}
mapfile -t stray < <(left)
if ((${#stray[@]})); then
    echo "isolated: stopping what the command left running: ${stray[*]}" >&2
    kill -TERM "${stray[@]}" 2>/dev/null || true
    deadline=$((SECONDS + 3)) # then KILL
    while ((${#stray[@]})) && ((SECONDS < deadline)); do
        sleep 0.2
        mapfile -t stray < <(left)
    done
    if ((${#stray[@]})); then kill -KILL "${stray[@]}" 2>/dev/null || true; fi
fi

held=1
listing >"$run/after"
if ! cmp -s "$run/before" "$run/after"; then
    echo "isolated: PROOF FAILED: your Lantern folders changed (< before, > after):" >&2
    diff "$run/before" "$run/after" | head -n 20 >&2 || true
    echo "isolated: (so would a Lantern of yours, or anything else writing there meanwhile)" >&2
    held=
fi
logs=0
while IFS= read -r -d '' log; do
    logs=$((logs + 1))
    if grep -q 'desktop: on a session bus' "$log"; then
        echo "isolated: PROOF FAILED: $log: the app reached a session bus" >&2
        held=
    elif grep -q 'desktop: no session bus' "$log"; then
        echo "isolated: $log: the app asked for the session bus and found none" >&2
    elif grep -q 'stage: the window opens' "$log"; then
        # With the stage up the app asks; a build from before it logged a bus it reached says nothing.
        echo "isolated: PROOF FAILED: $log: the stage opened, but the log doesn't say what the bus answered" >&2
        held=
    else
        echo "isolated: $log: the app never asked for the session bus" >&2
    fi
done < <(find "$run" -name app.log -print0)
if ((logs == 0)); then
    echo "isolated: no app.log in the run folder, so the bus went unchecked" >&2
fi
if [[ -z $held ]]; then exit 3; fi
echo "isolated: the proof held: your Lantern folders are as they were" >&2
exit "$status"
