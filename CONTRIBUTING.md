# Contributing

Thanks for helping. This is a small project, so the rules are few but they matter. This file
is the one place they are written; the other docs and the agents' skills point here.

## Before you start

- Read [ARCHITECTURE.md](ARCHITECTURE.md). If your change doesn't fit the
  design described there, open an issue first so we can discuss it.
- New *sources* (a Bible API, a hymnal, a stock-photo site...) are the
  easiest and most welcome contributions. See "Writing a new source" in the
  architecture document.
- An idea may already be planned, decided or turned down. [AGENTS.md](AGENTS.md#where-to-look)
  lists where each answer is, in the order to look, for people and agents alike.

## Issues and labels

Every issue has one type: `type:bug` (it doesn't do what the guide or the code says),
`type:feature` (something new), `type:finding` (noticed by a review or an agent, and not a
must-fix) or `type:root` (a root cause found by five whys). The issue forms set it. Findings
and root causes also get an area (`area:keys`, `area:search`, `area:plan`, `area:show`,
`area:stage`, `area:media`, `area:recovery`, `area:remote`, `area:sources`, `area:harness`,
`area:docs`, `area:release`), and findings a severity:

- `sev:room`: can change what the room sees, or lose or misdirect a go or back press.
- `sev:operator`: misleads the operator, blocks an action, or changes the plan unasked.
- `sev:dev`: developer-facing: code shape, docs, tests, the harness.

`scripts/labels.sh` holds every label and what it means: change them there, then run it.

An idea or feature decided against is closed as not planned with a one-line reason and the
`wontfix` label, never silently, so whoever has it next finds the answer.

| To see | Run |
|---|---|
| Issues with no type yet | `gh issue list --search '-label:"type:bug" -label:"type:feature" -label:"type:finding" -label:"type:root"'` |
| Bugs, features | `gh issue list --label type:bug`, `gh issue list --label type:feature` |
| Findings waiting for five whys | `gh issue list --label needs-5whys` |
| Root causes not ranked yet | `gh issue list --label type:root --search '-label:scheduled'` |
| Root causes ranked (in the order of the [roadmap](docs/ROADMAP.md#root-causes)) | `gh issue list --label type:root --label scheduled` |
| Findings closed into a root cause (each root's own are on its checklist) | `gh issue list --state closed --label rooted` |
| Ideas decided against | `gh issue list --state closed --label wontfix` |

## How a change gets merged

One request is one PR, squash-merged. `main` takes no direct pushes: a ruleset requires a PR
with the `check` job of `.github/workflows/ci.yml` (it waits for every CI job) and the
`changelog entry` check passing. Agents run the whole sequence below with the `ship` skill.

1. **Order.** Nothing comes first; say in the PR if the work depends on another PR.
   Planned work, and the root causes ranked for fixing, are in [docs/ROADMAP.md](docs/ROADMAP.md).
2. **Branch** from `main`: `feat/<topic>`, `fix/<topic>`, `docs/<topic>`, `chore/<topic>`.
   Keep each commit focused and use [Conventional Commits](https://www.conventionalcommits.org/):
   `feat: index local folders`, `fix(searcher): keep entries when a scan fails`.
3. **Check locally what you touched**: `cargo fmt --all`, then
   `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo test -p <crate>` for each
   crate you changed (`--workspace` when you changed something many crates use). A change to
   the app's screens runs `scripts/e2e.sh` on the matching script in `scripts/e2e/`. The app,
   its tests and `scripts/e2e.sh` run [off your desktop](#running-lantern-off-your-desktop). CI
   runs the full suite: the whole workspace on Linux, the app on Windows, and the engine crates
   (everything but `lantern-app`, which needs GStreamer) on Windows and macOS.
4. **Update `CHANGELOG.md`** under *Unreleased*: CI requires a new line there for any change
   under `crates/` or `sources/`. If users or extension authors wouldn't notice it (a
   refactor, tests), add the `no-changelog` label to the pull request instead; that re-runs
   only the changelog check.
5. **Open the PR** from the template (`.github/pull_request_template.md`), describing *why*,
   not only what. The title is one line a user would understand, because the release notes
   are written from the titles. A user-visible change updates the README in the same PR.
6. **Two reviews by two different agents, neither the PR's author**, posted on the PR:
   behaviour (CI's release build, the `lantern-linux` or `lantern-windows` artifact, against
   main's, trying to break what the PR claims) and design (the repo's `design-reviewer`
   agent, `.claude/agents/design-reviewer.md`, against [ARCHITECTURE.md](ARCHITECTURE.md),
   and [docs/DESIGN.md](docs/DESIGN.md) for the app's look). Their findings are sorted so:
   - **About the PR**: a line it adds or changes, its title or description, or a behaviour it
     claims or changes, even when an older bug is what breaks it.
   - **Must-fix**: a finding about the PR where the PR breaks or doesn't deliver what it
     claims, makes anything worse than on `main` (a regression it introduces, however small),
     or can lose a user's data or work. It is fixed on the PR as new commits, at its cause:
     the rule it breaks, on every path that reaches it, not only the case the review saw. Or
     it is shown wrong in a PR comment.
   - **Every other finding**, about the PR or not, is never fixed on the PR. It is filed as
     [Findings and root causes](#findings-and-root-causes) says, and listed in the PR's
     Findings line.
   - **Rounds.** Round 1 reviews the whole PR. When a round has must-fixes, both reviews run
     again once they are dealt with. From round 2 a review checks that each earlier finding
     was dealt with, reviews the lines changed since the last round, and raises any must-fix
     it sees in the PR; nothing else.

   A pushed branch is never rebased or force-pushed; bring `main` in with a merge commit. A
   clone with a `merge=union` driver for `CHANGELOG.md` merges cleanly where GitHub still
   reports a conflict, so after another PR merges, check this one's mergeability on GitHub.
7. **Merge** with a squash once CI is green and a round of both reviews has no must-fix. No
   one else has to approve it. The owner can say "hold" on any PR, and then it waits. Just
   before the merge, whoever merges (for agents, the `ship` flow) fills in the end of the
   description's Reviews section: how many rounds the reviews took, the time from opened to
   merged, and the finding issues filed. It becomes the merged commit's message, so a later
   five-whys pass can measure whether rounds converge.

## Findings and root causes

A finding fixed where it was seen tends to come back somewhere else. So the findings that
aren't must-fixes are collected, and fixed at the cause several of them share.

1. **One issue per finding.** Search the open issues first: a duplicate gets a comment there.
   Otherwise file it with the finding form: `type:finding`, `needs-5whys`, an area and a
   severity, and a body that names the PR it came from, where it was seen and how to see it.
   Agents use the `file-finding` skill.
2. **Five whys** run over every open `needs-5whys` issue when ten or more are open, and
   before each release (agents: the `lantern-root-causes` skill). Each root cause becomes a
   `type:root` issue, or a checkbox on an open one with the same cause, with an area and one
   cause label: `cause:no-owner` (no single owner for a state or a decision),
   `cause:rule-duplicated` (one rule written in several places), `cause:unstated-assumption`,
   `cause:unbounded-dependency`, `cause:harness-blind` (the checks can't see it) or
   `cause:process` (how the work is done). Its body holds the chain, the fix at the root, a
   small first step, and a checklist of the findings it explains. Each finding is then closed
   as a duplicate of its root, with the `rooted` label, or closed with the reason it doesn't
   hold on `main`.
3. **Ranking.** Root causes are ranked in the [roadmap](docs/ROADMAP.md#root-causes), and
   labelled `scheduled` once there. Each release fixes at least one ([Releasing](#releasing)).
4. **A root's fix** is an ordinary PR. Before its issue is closed, the fixer checks each
   finding on its checklist against `main`.

## Running Lantern off your desktop

Lantern reaches the desktop through whatever environment it starts in: the Wayland display
(its windows, the stage fullscreen), Hyprland (it reads and moves real outputs), the session
bus (with a stage up it asks the desktop to stay awake and hold notifications), the sound
output, and your own config, shows and cache. So the app, its tests and `scripts/e2e.sh`
never run in the environment you, or an agent, were given. Every run below starts from this
block, in the shell that runs it:

    run=~/.cache/lantern-run/<name>            # never /tmp: it is RAM
    mkdir -p "$run"/home/.cache/gstreamer-1.0
    cp ~/.cache/gstreamer-1.0/registry.*.bin "$run"/home/.cache/gstreamer-1.0/  # making it again takes 10 s
    sink=$(pactl load-module module-null-sink sink_name=lantern_quiet)
    unset HYPRLAND_INSTANCE_SIGNATURE SWAYSOCK DISPLAY
    export CARGO_HOME=${CARGO_HOME:-$HOME/.cargo} RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}
    export HOME=$run/home XDG_CONFIG_HOME=$run/home/.config XDG_DATA_HOME=$run/home/.local/share \
        XDG_CACHE_HOME=$run/home/.cache XDG_STATE_HOME=$run/home/.local/state \
        DBUS_SESSION_BUS_ADDRESS=unix:path=$run/no-bus \
        PULSE_SINK=lantern_quiet \
        WAYLAND_DISPLAY=<a sway of its own>

Why each one:
- `WAYLAND_DISPLAY` as given is your own screen: the windows would open there. `scripts/e2e.sh`
  starts a headless sway of its own. By hand, start one first, with an empty config so none of
  your own sway's autostarts run in it: `sway -c /dev/null` from your desktop opens in a window
  you can watch and type into, and with `WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=2
  WLR_LIBINPUT_NO_DEVICES=1` in front, as e2e.sh runs it, nothing shows. Its socket is the
  `wayland-N` it adds in `$XDG_RUNTIME_DIR`, and `swaymsg` reaches it with
  `SWAYSOCK=$XDG_RUNTIME_DIR/sway-ipc.$UID.<its pid>.sock`.
- `HYPRLAND_INSTANCE_SIGNATURE` set makes the app, and its tests, talk to the real Hyprland.
- `DBUS_SESSION_BUS_ADDRESS` points at a path that doesn't exist. Unset is not enough: zbus then
  falls back to `$XDG_RUNTIME_DIR/bus`, the real bus. A private bus (`dbus-run-session`) works
  too, but one with service dirs starts desktop services that outlive it.
- `PULSE_SINK` plays the sound into the null sink, so none comes out of the speakers.
- `HOME` and the `XDG_*` folders: a run writes shows, settings, thumbnails and downloads, and at
  start it deletes cached YouTube videos unused for 30 days. `CARGO_HOME` and `RUSTUP_HOME`
  keep cargo finding its toolchain once `HOME` has moved.

`lantern` takes no arguments: `lantern --version`, or any argument, starts the full app.

**Proof**, before trusting a run:
- Put something on the stage, then read the app's log: `desktop: no session bus` (or, on a
  private bus, `desktop: Awake can't be held here: …`). The bus is first asked when the stage
  opens, so a run that never puts anything on stage never logs either line.
- The windows are on that sway (`swaymsg -t get_tree`, with its `SWAYSOCK`, lists them), and
  nothing new showed on your screen.
- `~/.local/share/lantern`, `~/.config/lantern` and `~/.cache/lantern` in your real home have
  the same listing and mtimes as before the run.

**When done**, stop the app and the sway, `pactl unload-module "$sink"`, kill any private bus
you started and what it started, and delete `$run`. Keep the logs of anything you couldn't
explain, and say where they are.

**Tests.** `cargo test -p lantern-app`, or `--workspace`, which includes it, runs from the
block: the app's test build never asks the bus, but its tests read Hyprland's outputs, and the
stage's cache and the phone's data folder come from the environment.

**Scripted.** `scripts/e2e.sh <script> <outdir>` builds the app, runs it on two headless
outputs, follows a script from `scripts/e2e/` and screenshots both windows at every `shot`;
its header says the rest, and the options. It gives the app a home and a display of its own,
but passes the bus and the sound output through, and without sway it quietly uses your
Hyprland. So it runs from the block, with sway forced:

    E2E_COMPOSITOR=sway scripts/e2e.sh scripts/e2e/dashboard.script "$run"/e2e/dashboard

A prebuilt binary, such as CI's `lantern-linux` artifact, runs with
`E2E_NO_BUILD=1 E2E_RELEASE=1`, its binaries in `<dir>/release/` (made executable again:
artifacts lose the bit), and `CARGO_TARGET_DIR=<dir>`. Then read `<outdir>/app.log` and the
screenshots as the proof says.

`basic`, `media`, `library`, `dashboard`, `launcher`, `plans`, `timer`, `settings` (run it with
`LANTERN_CONFIG` pointing at a copy: it saves), `youtube-official`, `youtube` and `online`
(these need the network) cover hymns, images, video, PDFs, Bible passages, the dashboard,
bangs, plan files, YouTube's player, YouTube downloads and search, and image links. `youtube`
and `youtube-thumbs` go through yt-dlp, so run them with
`LANTERN_CONFIG=scripts/e2e/yt-dlp.toml`. `youtube-key` shows the key setup, and
`youtube-pick` picking on YouTube's site; its header says which configs show which answer. A
shot while planning has no stage picture: the stage window is closed then, and `windows.log`
says so.

The script commands are `Command::parse` in `crates/app/src/script.rs`. Their known gaps, so a
script that passes still proves what you meant:
- `press` calls the action directly, past the keyboard and the search box. A change to what a
  key does is checked with real keys, never with `press`.
- A script that plays the plan from its start needs `mode start`; `mode start` after `mode end`
  starts a show with no plan.
- A script can't give a step its own sound or picture.
- Nothing fails on its own: a script logs and screenshots, and you read them.
- The stage window stays on the dashboard's output until the first `shot` moves it, so timings
  before the first shot (a first picture, a sound start) are the harness's, not the app's.

**By hand.** Keys, focus and timing are checked with real keys: launch `target/debug/lantern`
from the block, with `LANTERN_CONFIG=scripts/e2e/config.toml` for the scripts' library, in a
sway you can see. Agents drive it with the `run-lantern` skill.

## Releasing

Versions follow [Semantic Versioning](https://semver.org/). Every crate
shares the one version in `[workspace.package]`.

Each release fixes at least one root cause: `scripts/release.sh` refuses unless a `type:root`
issue was closed as completed since the last tag, and names those it finds in the release
commit. A release that can't wait for one runs with `--urgent "<reason>"`, and the reason is
written into the release commit instead.

`scripts/changelog-draft.sh` lists the PRs merged since the last tag. Before a release,
check that *Unreleased* covers each of them, and give it a short paragraph on what matters,
then Added, Changed, Fixed, with anything breaking in bold.

1. Run the [five whys](#findings-and-root-causes) over the open findings first.
2. On a new branch from an up-to-date `main`, run `scripts/release.sh X.Y.Z` (or
   `scripts/release.sh X.Y.Z --urgent "<reason>"`). It checks for the root fix, sets the
   version, moves the changelog's *Unreleased* entries under `## [X.Y.Z] - date`, and commits.
3. Open a PR from it with `gh pr create --fill`, so its description, which becomes the
   merged commit's message, keeps the roots or the reason. CI's *release check* makes sure
   the version goes up and has its changelog section.
4. Merge it. On `main`, `release.yml` sees the new version, runs CI, tags
   `vX.Y.Z` and publishes a GitHub release with a Linux and a Windows
   build and that version's changelog notes.

## Code guidelines

- No `unsafe` (enforced by `#![forbid(unsafe_code)]` through workspace lints).
- Public items have doc comments (`missing_docs` warns).
- No panics on user input or I/O errors. Return errors, and skip bad files
  instead of failing a whole scan.
- Tests must not need the network. Mark tests that do with `#[ignore]`.
- Add a dependency only when it pays for itself. Add it to
  `[workspace.dependencies]` and refer to it with `.workspace = true`.
- Error messages are lowercase and have no trailing period.
