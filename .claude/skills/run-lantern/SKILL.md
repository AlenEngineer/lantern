---
name: run-lantern
description: Run the real Lantern app (or its tests) without touching the developer's desktop or data - scripted with scripts/e2e.sh, or driven by hand in a headless sway with real keys. Use to reproduce a bug, check a change in the real app, screenshot it, or before running `lantern` or `cargo test -p lantern-app` at all.
---

# Run Lantern

Lantern reaches the desktop through whatever the environment hands it: the Wayland display (its
windows, the stage fullscreen), Hyprland (it reads and moves real outputs), the session bus (with a
stage up it asks the desktop to stay awake and hold notifications), the sound output, and the
user's own config, shows and cache. Every run here gets its own of each, and proves it.

## 1. The isolated environment

Every way of running the app or its tests starts from this block, in the shell that runs it. Start
the headless sway first (step 3, or let `scripts/e2e.sh` start its own) so `WAYLAND_DISPLAY` can
name it.

    run=~/.cache/lantern-run/<name>            # never /tmp: it is RAM
    mkdir -p "$run"/home/.cache/gstreamer-1.0
    cp ~/.cache/gstreamer-1.0/registry.*.bin "$run"/home/.cache/gstreamer-1.0/  # rebuilding it takes 10 s
    sink=$(pactl load-module module-null-sink sink_name=lantern_quiet)
    unset HYPRLAND_INSTANCE_SIGNATURE SWAYSOCK DISPLAY
    export HOME=$run/home XDG_CONFIG_HOME=$run/home/.config XDG_DATA_HOME=$run/home/.local/share \
        XDG_CACHE_HOME=$run/home/.cache XDG_STATE_HOME=$run/home/.local/state \
        DBUS_SESSION_BUS_ADDRESS=unix:path=$run/no-bus \
        PULSE_SINK=lantern_quiet \
        WAYLAND_DISPLAY=<the headless sway's socket>

Why each one:
- `WAYLAND_DISPLAY` as given is the developer's own screen: the windows open there.
- `HYPRLAND_INSTANCE_SIGNATURE` set makes the app, and its tests, talk to the real Hyprland.
- `DBUS_SESSION_BUS_ADDRESS` points at a path that doesn't exist. Unset is not enough: zbus then
  falls back to `$XDG_RUNTIME_DIR/bus`, the real bus. A private bus (`dbus-run-session`) works too,
  but one with service dirs starts desktop services that outlive it.
- `HOME` and the `XDG_*` folders: a run writes shows, settings, thumbnails and downloads, and at
  start it deletes cached YouTube videos unused for 30 days.

`lantern` takes no arguments: `lantern --version`, or any argument, starts the full app.

**Proof**, before trusting a run:
- Put something on the stage, then read the app's log: `desktop: no session bus` (or, on a
  private bus, `desktop: Awake can't be held here: …`). The bus is first asked when the stage opens,
  so a run that never puts anything on stage never logs either line.
- The windows are on the headless sway (`swaymsg -t get_tree` there lists them), and nothing new
  showed on the developer's screen.
- `~/.local/share/lantern`, `~/.config/lantern` and `~/.cache/lantern` in the real home have the
  same listing and mtimes as before the run.

When done: `pactl unload-module "$sink"`, and step 4.

## 2. Tests

`cargo test -p lantern-app` from the block above (the test build of the app never asks the bus,
but its tests read Hyprland's outputs, and the stage's cache and the phone's data folder come from
the environment). Build under the machine's limits: `cargo` output never in `/tmp`.

## 3. Scripted: `scripts/e2e.sh`

`scripts/e2e.sh <script> <outdir>` builds the app, starts a headless sway of its own with a stage
and a dashboard output, gives the app a fresh home under `<outdir>`, runs a `scripts/e2e/*.script`
and screenshots both windows at each `shot NAME`. Read its header for the options. It sets the home
and the display itself, but passes the bus and the sound output through, and without sway installed
it silently uses the real Hyprland. So run it as:

    E2E_COMPOSITOR=sway DBUS_SESSION_BUS_ADDRESS=unix:path=$HOME/.cache/no-bus PULSE_SINK=lantern_quiet \
        scripts/e2e.sh scripts/e2e/show.script ~/.cache/lantern/e2e/show

with the null sink from step 1 loaded. A prebuilt binary (a CI artifact) runs with `E2E_NO_BUILD=1`
and `CARGO_TARGET_DIR` pointing at it. Then check `<outdir>/app.log` and the screenshots as in step 1.

The script commands are `Command::parse` in `crates/app/src/script.rs`. Its known gaps, so a script
that passes still proves what you meant:
- `press` calls the action directly, past the keyboard and the search box. A change to what a key
  does is checked with real keys (step 4), never with `press`.
- A script that plays the plan from its start needs `mode start`; `mode start` after `mode end`
  starts a show with no plan.
- A script can't give a step its own sound or picture.
- Nothing fails on its own: a script logs and screenshots, and you read them.
- The stage window stays on the dashboard's output until the first `shot` moves it, so timings
  before the first shot (a first picture, a sound start) are the harness's, not the app's.

## 4. By hand, with real keys

For anything about keys, focus or timing, drive the real app with the user-level
`linux-computer-use` skill (`~/.claude/skills/linux-computer-use`; read it in full). Its default is
a headless sway that never shows on the developer's screen. Start it with two outputs, set step 1's
block with its `WAYLAND_DISPLAY`, and launch `target/debug/lantern` with
`LANTERN_CONFIG=scripts/e2e/config.toml`. Find the windows with `swaymsg -t get_tree` and move the
stage to one output, the dashboard to the other.

Type with `wtype -s 150`: without the delay the first key is often dropped. A screenshot right after
a mode switch can show the old frame; wait for the change before taking it. Record timing bugs with
`wf-recorder`.

## 5. Finish

Stop the app and the sway session, unload the null sink, kill any private bus you started and what
it started, and delete the run's folder. Keep the logs of anything you couldn't explain, and say
where they are.
