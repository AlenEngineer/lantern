---
name: run-lantern
description: Run the real Lantern app, or its tests, off the developer's desktop and data - scripted with scripts/e2e.sh, or by hand with real keys in a headless sway - and prove it stayed off. Use before running `lantern`, `cargo test -p lantern-app` or `scripts/e2e.sh` at all, to reproduce a bug, check a change in the real app, try a PR's CI build, or screenshot it.
---

# Run Lantern

CONTRIBUTING.md, "Running Lantern off your desktop", is the environment, its proof, the tests
and `scripts/e2e.sh`. Read that section in full first. This is what an agent adds to it.

## Every Bash call is a new shell

So everything a later call reads goes in two files, with every path written out (no `~`, no
`$HOME`: inside the block `HOME` is the run's):

- `"$run"/where.sh`: the `run=` line, and, by hand, `SKILL_DIR=` and `CU_STATE_FILE=` with
  their real paths. It sets nothing else, so a call that needs your real login or config (`gh`,
  `session.sh start` and `stop`) sources only this one.
- `"$run"/env.sh`: `source` of `where.sh`, then, by hand, `source` of `$CU_STATE_FILE`, then
  `sink=` with the module the null sink got, and the block's `unset` and `export` lines (with
  `WAYLAND_DISPLAY=$CU_WAYLAND_DISPLAY` by hand). Source it at the start of every call that
  runs the app, its tests or e2e, and at the end to unload the sink.

Run the block's first lines (the run folder, the GStreamer registry, the null sink) once.
Check `free -h` before anything builds.

## A PR's build

A behaviour review runs CI's build, never a local one. `gh` needs your real login, so the
download sources only `where.sh`:

    source <run folder>/where.sh
    gh run download <run-id> -n lantern-linux -D "$run"/art/release
    chmod +x "$run"/art/release/lantern "$run"/art/release/lantern-web

Then run it through e2e as CONTRIBUTING says, with `"$run"/art` as `<dir>`, or launch
`"$run"/art/release/lantern` by hand as below.

## By hand, with real keys

For anything about keys, focus or timing:

1. Before the block (the paths below use your real `HOME`), start a headless sway with two
   outputs with the user-level `linux-computer-use` skill, which isn't in this repo
   (`~/.claude/skills/linux-computer-use` or `~/.agents/skills/linux-computer-use`; read its
   SKILL.md in full): `eval "$("$SKILL_DIR"/scripts/session.sh start 2)"`. It never shows on
   the developer's screen.
2. Write `SKILL_DIR=` and `CU_STATE_FILE=` into `where.sh`, and source `env.sh` from here on.
3. Launch `target/debug/lantern` (or the CI build) with
   `LANTERN_CONFIG=scripts/e2e/config.toml`, its log in `"$run"/app.log`.
4. Find the windows with `SWAYSOCK=$CU_SWAYSOCK swaymsg -t get_tree`, and put the stage on one
   output and the dashboard on the other:
   `SWAYSOCK=$CU_SWAYSOCK swaymsg '[app_id="lantern-stage"] move to output HEADLESS-1'`, and
   `lantern-dashboard` to `HEADLESS-2`.
5. Type with `wtype -s 150`: without the delay the first key is often dropped. A screenshot
   right after a mode switch can show the old frame; wait for the change before taking it.
   Record timing bugs with `wf-recorder`.

## Finish

Do CONTRIBUTING's proof and its "When done", and stop the sway, in a call
that sources only `where.sh`: `"$SKILL_DIR"/scripts/session.sh stop "$CU_STATE_FILE"`. Report what each proof line showed,
and where the logs you kept are.
