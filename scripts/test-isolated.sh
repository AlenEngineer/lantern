#!/usr/bin/env bash
# Checks that only desktop.rs reaches the desktop, and that a run of
# scripts/isolated.sh gets nothing of the caller's but what it lists, stops
# what it started, and fails on a log that doesn't prove it (#492). Needs a
# sound server, no display and no build; CI runs it.
#
#   scripts/test-isolated.sh
set -euo pipefail
cd "$(dirname "$0")/.."

fails=0
fail() {
    echo "FAIL $1" >&2
    fails=1
}

desktop='zbus|hyprctl|HYPRLAND_|"sh"'
if git grep -nE "$desktop" -- 'crates/*.rs' 'sources/*.rs' ':!crates/app/src/desktop.rs' >&2; then
    fail "the lines above reach the bus, Hyprland or a shell outside crates/app/src/desktop.rs"
fi

# The runs' folders, and the Lantern folders they watch, go in a home of this
# script's own.
home=$(mktemp -d "$HOME/.cache/lantern-test-isolated-XXXX")
trap 'rm -rf "$home"' EXIT
isolated() { HOME=$home scripts/isolated.sh "$@"; }

# Whatever is planted in the caller's environment stays out, a name nobody
# thought of too, and three detached processes are stopped: one plain, one
# that drops its environment, one started with --join.
status=0
# shellcheck disable=SC2016  # for the inner bash
env HYPRLAND_INSTANCE_SIGNATURE=planted-host DBUS_SESSION_BUS_ADDRESS=unix:path=/planted-host \
    SSH_AUTH_SOCK=/planted-host DISPLAY=planted-host SWAYSOCK=/planted-host \
    LANTERN_UNHEARD_OF=planted-host HOME="$home" scripts/isolated.sh -- bash -c '
    if env | grep planted-host; then exit 10; fi
    for dir in "$XDG_RUNTIME_DIR" "$TMPDIR"; do
        [[ -d $dir && $dir == "$ISOLATED_RUN"/* && -z $(ls -A "$dir") ]] || exit 11
    done
    [[ $$ == "$BASHPID" ]] || exit 13
    if LANTERN_UNHEARD_OF=planted-host "$BASH" -c ". \"\$ISOLATED_RUN/env.sh\" && env" |
        grep planted-host; then exit 12; fi
    setsid sleep 600 & echo "plain $!"
    env -i "$(command -v setsid)" sleep 600 & echo "bare $!"
    scripts/isolated.sh --join "$ISOLATED_RUN" -- setsid sleep 600 & echo "joined $!"
    sleep 1' >"$home/out" 2>"$home/err" || status=$?
cat "$home/out" "$home/err"
[[ $status == 0 ]] || fail "the planted run exited with $status (10: a planted value got in, 11: a dir isn't its own, 12: env.sh lets one in, 13: the command was rewritten)"
[[ $(wc -l <"$home/out") == 3 ]] || fail "the three processes weren't started"
while read -r what pid; do
    kill -0 "$pid" 2>/dev/null || continue
    kill "$pid"
    if [[ $what == bare ]] && grep -q 'no systemd user session' "$home/err"; then
        echo "not checked: only a systemd user session holds a process that drops its environment"
    else
        fail "the $what process outlived its run"
    fi
done <"$home/out"

# The proof: WANTED STATUS, what the run leaves in its folder.
app=$(jq -r .identifier crates/app/tauri.conf.json)
on='desktop: on a session bus' none='desktop: no session bus' stage='stage: the window opens'
for line in "$on" "$none" "$stage"; do
    git grep -qF "\"$line" -- crates/app/src || fail "the proof reads \"$line\", which the app never logs"
done
while IFS='|' read -r want left; do
    status=0
    isolated -- sh -c "cd \"\$ISOLATED_RUN\" && $left" 2>"$home/err" || status=$?
    [[ $status == "$want" ]] || { cat "$home/err" >&2 && fail "exit $status, not $want, after: $left"; }
done <<CASES
0|true
3|mkdir "\$XDG_DATA_HOME/$app"
0|mkdir "\$XDG_DATA_HOME/$app" && echo "$none: gone" >app.log
3|echo "$on" >app.log
3|echo "$stage" >app.log
0|echo "$stage" >app.log && echo "$none: gone" >>app.log
CASES

((fails == 0)) && echo "only desktop.rs reaches the desktop, and an isolated run stays off it"
exit $fails
