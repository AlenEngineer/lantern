#!/usr/bin/env bash
# Runs a command cut off from your desktop and your own Lantern, then proves it was.
#
#   scripts/isolated.sh [--display headless|none] [--keep] -- <command...>
#   scripts/isolated.sh --join <run folder> -- <helper...>
#
#   scripts/isolated.sh -- cargo test -p lantern-app
#   scripts/isolated.sh --display headless -- \
#       sh -c 'target/debug/lantern 2>"$ISOLATED_RUN/app.log"'
#   scripts/isolated.sh --join <run folder> -- wf-recorder -o HEADLESS-1 -f <file>
#
# Lantern reaches your desktop through what its environment hands it. So the
# command starts from an empty one, and gets only what is listed here:
#
# - of yours, when set: the names in `yours` below (PATH, the locale, what
#   cargo needs, LANTERN_CONFIG). Cargo and rustup keep their homes.
# - run folder, ~/.cache/lantern-isolated/<id> (never /tmp: it is RAM),
#   named in $ISOLATED_RUN, with a fresh HOME, XDG_* folders and TMPDIR in
#   it: the usual folders, and your GStreamer registry (making it again
#   takes 10 s).
# - runtime dir, an empty one in the run folder: your session bus,
#   Hyprland, PipeWire and ssh-agent have their sockets in yours.
# - session bus, one that isn't there: DBUS_SESSION_BUS_ADDRESS names a
#   path that doesn't exist, and so does $XDG_RUNTIME_DIR/bus, where a
#   client falls back to. That holds for every library in the app, the
#   webview's too, not only the connection the proof reads about.
# - sound output, a null sink in PULSE_SINK: nothing plays on your speakers.
#   PULSE_SERVER is your sound server, the one thing of your desktop's that
#   stays in reach, since the sink lives there.
# - display. --display none, the default, for tests: none at all.
#   WAYLAND_DISPLAY names a socket that doesn't exist, since a client with
#   it unset tries wayland-0. --display headless: a headless sway with a
#   stage output and a dashboard output, in WAYLAND_DISPLAY and SWAYSOCK.
#   Nothing shows on your screen.
#
# Still yours inside it, then: those names, cargo's and rustup's homes, the
# sound server and the network. With ISOLATED_RUN set, the app's phone
# remote listens on this machine alone, on any free port.
#
# After the command, the proof, which fails the run when it doesn't hold:
#
# - your ~/.config/lantern, ~/.local/share/lantern, ~/.cache/lantern and the
#   webview's ~/.local/share/org.lantern.app list the same files, sizes and
#   mtimes as before. A Lantern of yours running meanwhile, or anything else
#   writing there, changes them too.
# - no app.log in the run folder says the app reached a session bus. The app
#   logs the outcome once, the first time it asks (`desktop: no session bus`
#   or `desktop: on a session bus`): when the projector is first in use,
#   stage window open or not. A log whose stage opened with neither line
#   fails too. Write the app's log there, as above: a run with a display, or
#   one Lantern left its webview's folder in, fails without one.
# - nothing the command started is left running: what is gets TERM, and
#   KILL 3 s later, before the proof. A systemd slice holds the command and
#   every --join helper, so nothing leaves it by dropping its environment or
#   its session. With no systemd user session, a process is found by the
#   ISOLATED_COMMAND in its environment, and one that drops it is missed;
#   the first line printed says which. The slice sits in the caller's, and
#   the command keeps the caller's memory cap.
#
# --join starts a helper, such as a recorder, in a run still going: in its
# environment, and stopped with it. $ISOLATED_RUN/env.sh sets that
# environment in a shell of yours instead, to drive the app with wtype,
# swaymsg or grim, as the run-lantern skill does; what you start there is
# yours, and left alone. Sourced, it hides your gh login and your desktop's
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
    echo "       $0 --join <run folder> -- <helper...>" >&2
    exit 2
}
display=none
keep=
join=
while [[ $# -gt 0 && $1 != -- ]]; do
    case $1 in
    --display)
        [[ $# -ge 2 ]] || usage
        display=$2
        shift 2
        ;;
    --join)
        [[ $# -ge 2 ]] || usage
        join=$2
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

# systemd's user manager, whatever bus the caller's environment names. The
# command runs as written: systemd-run would make each $$ in it a $.
manager=(env -u DBUS_SESSION_BUS_ADDRESS XDG_RUNTIME_DIR="/run/user/$UID")
scope=("${manager[@]}" systemd-run --user --scope --quiet --collect
    --expand-environment=no)

if [[ -n $join ]]; then
    if [[ ! -f $join/env.sh ]]; then
        echo "isolated: no run is going in $join" >&2
        exit 1
    fi
    hold=()
    if [[ -s $join/slice ]]; then hold=("${scope[@]}" --slice="$(<"$join/slice")"); fi
    # shellcheck disable=SC2016  # for the inner bash
    exec "${hold[@]}" env -i "$BASH" -c '. "$0" && ISOLATED_COMMAND=$ISOLATED_RUN exec "$@"' \
        "$join/env.sh" "$@"
fi

# Asked of env itself, before anything is made: a version number says nothing
# about an env that isn't GNU's.
if ! env --default-signal=INT,QUIT true 2>/dev/null; then
    echo "isolated: needs GNU coreutils 8.31 or later, for \`env --default-signal\`;" \
        "this env is: $(env --version 2>/dev/null | head -n 1 || true)" >&2
    exit 1
fi

cache=${XDG_CACHE_HOME:-$HOME/.cache}
data=${XDG_DATA_HOME:-$HOME/.local/share}
# The webview's data folder: the identifier in crates/app/tauri.conf.json.
webview=org.lantern.app
# Your own Lantern folders: where the app writes when nothing stops it.
mine=("${XDG_CONFIG_HOME:-$HOME/.config}/lantern" "$data/lantern" "$data/$webview" "$cache/lantern")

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
slice=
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
    if [[ -n $slice ]]; then "${manager[@]}" systemctl --user stop "$slice" || true; fi
    if [[ -n $keep || $status -ne 0 ]]; then
        echo "isolated: kept $run" >&2
    else
        rm -rf "$run"
    fi
}
trap cleanup EXIT

home=$run/home
mkdir -p "$run/tmp" "$home"/{Documents,Downloads,Music,Pictures,Videos,.config,.local/share,.local/state} \
    "$home/.cache/gstreamer-1.0"
mkdir -m 700 "$run/runtime"
for registry in "$cache"/gstreamer-1.0/registry.*.bin; do
    if [[ -f $registry ]]; then cp "$registry" "$home/.cache/gstreamer-1.0/"; fi
done

if ! module=$(pactl load-module module-null-sink "sink_name=$sink" \
    "sink_properties=device.description=$sink"); then
    echo "isolated: no null sink to keep the sound off your speakers; not running" >&2
    exit 1
fi

server=$(LC_ALL=C pactl info | sed -n 's/^Server String: //p')

# All the command gets: what isn't here, it doesn't have.
isolated=(HOME="$home" XDG_CONFIG_HOME="$home/.config" XDG_DATA_HOME="$home/.local/share"
    XDG_CACHE_HOME="$home/.cache" XDG_STATE_HOME="$home/.local/state"
    XDG_RUNTIME_DIR="$run/runtime" TMPDIR="$run/tmp"
    CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
    DBUS_SESSION_BUS_ADDRESS="unix:path=$run/no-bus" ISOLATED_RUN="$run"
    PULSE_SERVER="$server" PULSE_SINK="$sink")
yours=(PATH USER LOGNAME SHELL TERM TZ LANG LC_ALL LANTERN_CONFIG
    RUST_LOG RUST_BACKTRACE RUSTFLAGS RUSTUP_TOOLCHAIN RUSTC_WRAPPER
    CARGO_TARGET_DIR CARGO_BUILD_JOBS CARGO_TERM_COLOR)
for name in "${yours[@]}"; do
    if [[ -n ${!name+set} ]]; then isolated+=("$name=${!name}"); fi
done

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
    swaysock=$run/runtime/sway.sock # sway listens where SWAYSOCK says
    isolated+=(SWAYSOCK="$swaysock")
    env -i "${isolated[@]}" WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=2 WLR_LIBINPUT_NO_DEVICES=1 \
        sway -c "$run/sway.conf" >"$run/sway.log" 2>&1 &
    sway=$!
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
    # New windows open on the dashboard's output.
    swaymsg -s "$swaysock" 'workspace dashboard' >/dev/null
fi
isolated+=(WAYLAND_DISPLAY="$wayland")

# The same environment for other shells, to drive a command left running (see
# the header): the rest of what the shell exports goes.
{
    printf 'export %q\n' "${isolated[@]}"
    names=$(printf '%s|' "${isolated[@]%%=*}")
    echo "unset \$(env | grep -oE '^[A-Za-z_][A-Za-z_0-9]*=' | tr -d = |" \
        "grep -vxE '${names}PWD|OLDPWD|SHLVL|_')"
} >"$run/env.sh"

# The slice that holds what the command starts: in the caller's slice, whose
# limits stay, or a login shell's, which has none, on its own. The caller's
# own memory cap is copied, since the command leaves its cgroup.
hold=()
cgroup=
name=${run##*/}
for inherit in --slice-inherit ""; do
    cgroup=$("${scope[@]}" ${inherit:+"$inherit"} --slice="lantern_${name//-/_}" \
        sed -n 's/^0:://p' /proc/self/cgroup 2>/dev/null) || cgroup=
    cgroup=${cgroup%/*}
    if [[ $cgroup == *"lantern_${name//-/_}.slice" ]]; then
        slice=${cgroup##*/}
        cgroup=/sys/fs/cgroup$cgroup
        echo "$slice" >"$run/slice"
        hold=("${scope[@]}" --slice="$slice")
        own=/sys/fs/cgroup$(sed -n 's/^0:://p' /proc/self/cgroup)
        for cap in memory.max:MemoryMax memory.swap.max:MemorySwapMax; do
            value=$(cat "$own/${cap%:*}" 2>/dev/null) || continue
            if [[ $value != max ]]; then hold+=(-p "${cap#*:}=$value"); fi
        done
        break
    fi
    cgroup=
done

echo "isolated: in $run, display $display ($wayland), sound to $sink," \
    "held by ${slice:-ISOLATED_COMMAND alone: no systemd user session}" >&2
# A signal to this script ends the command, and the proof still runs. The
# command runs in the background, so the trap can pass the signal on, but
# with Ctrl-C and its input as in the foreground: bash would have it ignore
# SIGINT and SIGQUIT, and everything it starts would inherit that.
"${hold[@]}" env -i --default-signal=INT,QUIT "${isolated[@]}" ISOLATED_COMMAND="$run" "$@" <&0 &
child=$!
trap 'kill -TERM "$child" 2>/dev/null || true' HUP INT TERM
status=0
while true; do
    wait "$child" && status=0 || status=$?
    # wait returns early when a trapped signal arrives; the child may still be running.
    kill -0 "$child" 2>/dev/null || break
done
trap : HUP INT TERM # the proof runs to its end

rm -f "$run/env.sh" # no helper joins from here on

# What the command started and left running would go on in the run's
# environment after its sink and sway go, so it is stopped before the proof:
# every process in the slice or, with none, every one carrying
# ISOLATED_COMMAND, which only the command and --join get (not env.sh, so
# what you start from a shell that sourced it is left alone).
left() {
    local environ pid
    if [[ -n $cgroup ]]; then
        find "$cgroup" -name cgroup.procs -exec cat {} + 2>/dev/null || true
        return 0
    fi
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
        # With the stage up the app asks.
        echo "isolated: PROOF FAILED: $log: the stage opened, but the log doesn't say what the bus answered" >&2
        held=
    else
        echo "isolated: $log: the app never asked for the session bus" >&2
    fi
done < <(find "$run" -name app.log -print0)
if ((logs == 0)); then
    # The webview makes its folder as the app starts.
    if [[ $display == headless || -n $(find "$run" -name "$webview" -print -quit) ]]; then
        echo "isolated: PROOF FAILED: no app.log in the run folder, so nothing says what the bus" \
            "answered; start the app with 2>\"\$ISOLATED_RUN/app.log\"" >&2
        held=
    else
        echo "isolated: Lantern didn't run, so there is no app.log to check" >&2
    fi
fi
if [[ -z $held ]]; then exit 3; fi
echo "isolated: the proof held: your Lantern folders are as they were" >&2
exit "$status"
