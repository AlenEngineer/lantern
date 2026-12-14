---
name: run-lantern
description: Run the real Lantern app (or its tests) without touching the developer's desktop or data - scripted with scripts/e2e.sh, or driven by hand in a headless sway with real keys. Use to reproduce a bug, check a change in the real app, screenshot it, or before running `lantern` or `cargo test -p lantern-app` at all.
---

# Run Lantern

Lantern reaches the desktop through whatever the environment hands it: the session bus (it asks the
desktop to stay awake and hold notifications while a stage is up), Hyprland (it reads and moves real
outputs), and the user's own config and shows. Every run here gets its own of each, and proves it.

## 1. Isolate, then prove it

Every way of running the app or its tests starts from this environment:

| Variable | Value | Why |
|---|---|---|
| `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `XDG_STATE_HOME` | under a fresh folder in `~/.cache/` | a run writes shows, settings and thumbnails; `/tmp` is RAM |
| `DBUS_SESSION_BUS_ADDRESS` | `unix:path=<a path that does not exist>` | unset is not enough: the app then falls back to `$XDG_RUNTIME_DIR/bus`, the real bus |
| `HYPRLAND_INSTANCE_SIGNATURE`, `SWAYSOCK`, `DISPLAY` | unset | with Hyprland's set, the app and its tests talk to the real compositor |
| `PULSE_SINK` | a null sink | so no sound plays |

Proof, before trusting the run: the app's log has `desktop: no session bus`, and nothing appeared
under the real `~/.local/share/lantern` or `~/.config/lantern`.

`lantern` takes no arguments: `lantern --version`, or any argument, starts the full app, on real data
unless the environment above is set.

For tests: `env -u HYPRLAND_INSTANCE_SIGNATURE DBUS_SESSION_BUS_ADDRESS=unix:path=$HOME/.cache/no-bus cargo test -p lantern-app`.

## 2. Scripted: `scripts/e2e.sh`

`scripts/e2e.sh <script> <outdir>` builds the app, starts a headless sway of its own with a stage and
a dashboard output, gives the app a fresh home under `<outdir>`, runs a `scripts/e2e/*.script` and
screenshots both windows at each `shot NAME`. Read its header for the options (`E2E_NO_BUILD`,
`E2E_DATA`, `E2E_RECORD`, `E2E_RELEASE`). It still passes the caller's bus through, so set the bus
from step 1 on the command line:

    DBUS_SESSION_BUS_ADDRESS=unix:path=$HOME/.cache/no-bus scripts/e2e.sh scripts/e2e/show.script ~/.cache/lantern/e2e/show

Then check `<outdir>/app.log` for `desktop: no session bus` and look at the screenshots.

The script commands are `Command::parse` in `crates/app/src/script.rs`. Its known gaps, so a script
that passes still proves what you meant:
- `press` calls the action directly, past the keyboard and the search box. A change to what a key
  does is checked with real keys (step 3), never with `press`.
- The app opens in Show; a script that plays the plan from the start needs `mode start`, and
  `mode start` after `mode end` starts a show with no plan.
- A script can't give a step its own sound or picture.
- Nothing fails on its own: a script logs and screenshots, and you read them.
- The stage window stays on the dashboard's output until the first `shot` moves it, so timings
  before the first shot (a first picture, a sound start) are the harness's, not the app's.

## 3. By hand, with real keys

For anything about keys, focus or timing, drive the real app through the `linux-computer-use`
skill: read it in full; its default is a headless sway that never shows on the user's screen.
Start it with two outputs, launch `target/debug/lantern` with the environment from step 1 plus
`WAYLAND_DISPLAY` of that sway and `LANTERN_CONFIG=scripts/e2e/config.toml`, and copy the GStreamer
registry into the fresh home as `scripts/e2e.sh` does (making it again takes ten seconds). Find
the windows with `swaymsg -t get_tree` and move the stage to one output, the dashboard to the other.

Type with `wtype -s 150`: without the delay the first key is often dropped. A screenshot right after
a mode switch can show the old frame; wait for the change before taking it. Record timing bugs
with `wf-recorder`.

## 4. Finish

Stop the app and the sway session, remove null sinks and any private bus processes you started,
and delete the run's folder. Keep the logs of anything you couldn't explain, and say where they are.
