---
name: run-lantern
description: Run the real Lantern app, or its tests, off the developer's desktop and data - by hand, with real keys in a headless sway - and prove it stayed off. Use before running `lantern` or `cargo test -p lantern-app` at all, to reproduce a bug, check a change in the real app, try a PR's CI build, or screenshot it.
---

# Run Lantern

CONTRIBUTING.md, "Running Lantern off your desktop", is the environment, its proof and the
tests, all through `scripts/isolated.sh`. Read that section, and the script's header, in full
first. This is what an agent adds to it.

`scripts/e2e.sh`, the scripted run, is temporarily unavailable: the Tauri app has no driver for
it yet, and a follow-up PR brings one. Don't run it; check by hand as below, and report the
scripted run as not checked.

Check `free -h` before anything builds. Every Bash call is a new shell, so the app and its
tests only ever run as the command of `scripts/isolated.sh`, never by sourcing its `env.sh`
into a call of your own and launching from there: then nothing proves the run.

## A PR's build

A behaviour review runs CI's build, never a local one. `gh` runs in your own shell, outside
`isolated.sh`, which would hide its login. Pick a folder under `~/.cache` (never /tmp: it is RAM)
and write its full path, `/home/…/art` below, into every command, since no variable outlives
the call that set it:

    gh run download <run-id> -n lantern-linux -D /home/…/art/release
    chmod +x /home/…/art/release/lantern

Then run it by hand as below, with `/home/…/art/release/lantern` in place of
`target/debug/lantern`.

## By hand, with real keys

For anything about the screens, keys, focus or timing:

1. Start the app as CONTRIBUTING's "By hand" says, with `--keep`, as a background Bash call.
   Its first line names the run folder: `isolated: in <run>, display headless (wayland-N), …`.
2. In every later call, `source <run>/env.sh` first: it gives that call the run's
   `WAYLAND_DISPLAY`, `SWAYSOCK` and home. Run nothing of your own (`gh`, git pushes) in such
   a call.
3. The app starts with the dashboard alone. Press F7 in it to open the stage, then put each on
   its output, by title: `swaymsg '[title="^Lantern stage$"] move to output HEADLESS-1'` and
   `swaymsg '[title="^Lantern$"] move to output HEADLESS-2'`. `swaymsg -t get_tree` lists the
   windows.
4. Type with `wtype -s 150`: without the delay the first key is often dropped. Screenshot with
   `grim -o HEADLESS-1 <file>` (or `HEADLESS-2`); a shot right after a mode switch can show the
   old frame, so wait for the change. Record timing bugs with
   `scripts/isolated.sh --join <run> -- wf-recorder -o HEADLESS-1 -f <file>`, as a background
   call: it runs in the run's environment, and is stopped with it.
5. Write files you keep (screenshots, notes) to full paths outside the run folder: after
   `source <run>/env.sh`, `~` is the run's home, deleted with it.
6. Open the stage, or run a show of a plan, before you finish: the app asks the bus only then,
   so otherwise the bus goes unchecked. Without an `app.log` the run fails.

## Finish

Stop the app with `kill $(cat <run>/app.pid)`. `isolated.sh` then runs the
proof and stops the sway and the sink. Read its last lines and report what each said, and
where the run folder is. Delete the run folder once nothing in it needs explaining.
