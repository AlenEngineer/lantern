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
and root causes also get an area, and findings a severity and a reach. `scripts/labels.sh` is
the one list of labels and what each means, severities and reaches worst first: read them
there, change them there, then run it.

An idea or feature decided against is closed as not planned with a one-line reason and the
`wontfix` label, never silently, so whoever has it next finds the answer.

| To see | Run |
|---|---|
| Issues with no type yet | `gh issue list --search '-label:"type:bug" -label:"type:feature" -label:"type:finding" -label:"type:root"'` |
| Bugs, features | `gh issue list --label type:bug`, `gh issue list --label type:feature` |
| Findings waiting for five whys | `gh issue list --label needs-5whys` |
| Findings parked for a repeating root | `gh issue list --label candidate-root` |
| Root causes not ranked yet | `gh issue list --label type:root --search '-label:scheduled'` |
| Root causes ranked (in the order of the [roadmap](docs/ROADMAP.md#root-causes)) | `gh issue list --label type:root --label scheduled` |
| Findings closed into a root cause (each root's own are on its checklist) | `gh issue list --state closed --label rooted` |
| Ideas decided against | `gh issue list --state closed --label wontfix` |
| Findings closed as not reachable in use | `gh issue list --state closed --label reach:contrived` |

### Areas and scopes

The areas are also the scopes. Each `area:` line in `scripts/labels.sh` gives what the area
covers and the paths it lives in, so the one list says both. An area is a concern, not always
a directory: two areas' paths can overlap, and a change can fall in two.

- A commit's [Conventional Commits](https://www.conventionalcommits.org/) scope and a branch's
  topic start with an area's name: `fix(show): …`, `fix/show-<topic>`. A change in two areas
  takes the one it is about. `git diff --name-only origin/main... | scripts/areas.sh` names
  the areas its paths fall in.
- Each PR gets the `area:` labels of the paths it touches, from the same list, by
  `.github/workflows/areas.yml`. It only adds; a wrong one is taken off by hand. No check
  fails on an area or a scope.
- A new file or directory, or a moved one, goes into an area's paths in the same PR, or onto
  the unmapped list in `scripts/labels.sh` with the reason it is in no area:
  `scripts/check-labels.sh` fails on a tracked file that is in neither, and on a path that
  matches no file.

## How a change gets merged

One request is one PR, squash-merged. `main` takes no direct pushes: a ruleset requires a PR
with the `check` job of `.github/workflows/ci.yml` (it waits for every CI job) and the
`changelog entry` check passing. Agents run the whole sequence below with the `ship` skill.

1. **Order.** Nothing comes first; say in the PR if the work depends on another PR.
   Planned work, and the root causes ranked for fixing, are in [docs/ROADMAP.md](docs/ROADMAP.md).
2. **Branch** from `main` as `feat/`, `fix/`, `docs/` or `chore/` and a topic, and keep each
   commit focused. [Areas and scopes](#areas-and-scopes) says how the topic and each commit's
   message are named.
3. **Check locally what you touched**: `cargo fmt --all`, then
   `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo test -p <crate>` for each
   crate you changed (`--workspace` when you changed something many crates use), and
   `bun run --cwd ui check && bun run --cwd ui build` for `ui/` changes. A change to the app's
   screens runs `scripts/e2e.sh` on the matching script in `scripts/e2e/`. The app, its tests
   and `scripts/e2e.sh` run [off your desktop](#running-lantern-off-your-desktop). CI runs the
   full suite: `ui/` type-check and build, the whole Rust workspace on Linux, the app on
   Windows, and the engine crates (everything but `lantern-app`) on Windows and macOS.
4. **Update `CHANGELOG.md`** under *Unreleased*: CI requires a new line there for any change
   under `crates/`, `sources/` or `ui/`. If users or extension authors wouldn't notice it (a
   refactor, tests), add the `no-changelog` label to the pull request instead; that re-runs
   only the changelog check.
5. **Open the PR** from the template (`.github/pull_request_template.md`), describing *why*,
   not only what. The title is one line a user would understand, because the release notes
   are written from the titles. A user-visible change updates the README in the same PR.

   Verification holds results, not promises, before the reviews start, so the reviews read
   them. A run still going waits, or Verification lists it as not checked. Each result is in
   Verification itself, or in a comment it links, as the numbers or log lines that show it
   and the commit it ran on, not only a path on one machine. A run another thread or agent
   owns counts only once its result is there. A later commit that touches what a result
   covers runs it again or lists it as not checked.
6. **Two reviews by two different agents, neither the PR's author**, posted on the PR:
   behaviour (CI's release build, the `lantern-linux` or `lantern-windows` artifact, against
   main's, trying to break what the PR claims) and design (the repo's `design-reviewer`
   agent, `.claude/agents/design-reviewer.md`, against [ARCHITECTURE.md](ARCHITECTURE.md),
   and [docs/DESIGN.md](docs/DESIGN.md) for the app's look). Each reviewer reads the PR's
   description and every comment on it. It writes each finding's scenario: who is hurt, as a
   severity, and how it is reached in use, as a reach (both in `scripts/labels.sh`), with what
   someone is doing when it happens. And it sorts its findings so:
   - **About the PR**: a line it adds or changes, its title or description, or a behaviour it
     claims or changes, even when an older bug is what breaks it.
   - **Must-fix**: a finding about the PR where the PR breaks or doesn't deliver what it
     claims, makes anything worse than on `main` (a regression it introduces, however small,
     time included), goes against a recorded decision (AGENTS.md, "Where to look") without
     saying so, or can lose a user's data or work. It is fixed on the PR as new commits, at
     its cause: the rule it breaks, on every path that reaches it, not only the case the
     review saw. A second must-fix on the same operation isn't patched a third time: the
     operation is reshaped to go through one function that holds the rule. Or it is shown
     wrong in a PR comment. One that needs the owner's call goes to the owner, and their
     answer is posted on the PR.
   - **Every other finding**, about the PR or not: a small, localized non-must-fix on lines the
     PR itself adds or changes (a doc typo, a missing re-export, a one-line nit, splitting a
     helper the PR just added) may be fixed alongside a must-fix round instead of being filed,
     and listed in the PR's Findings line as `fixed in round N: <one line>` so the class stays
     visible. Only rounds that already have a must-fix do this, so a zero-must-fix round still
     merges immediately. Everything else — wider refactors and anything outside the PR's new
     lines — is never fixed on the PR; it is filed as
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
   before the merge, read the description once more so it promises nothing still to come, and
   re-check every finding issue filed or commented on during this PR's earlier review rounds
   against the final head: close any that later commits fixed (`not planned`, removing
   `needs-5whys`, commenting `Doesn't hold on main at <sha>: <what was checked>.`), and update
   stale file/line references to the final head. Then whoever merges (for agents, the `ship`
   flow) fills in the end of the description's Reviews section: how many rounds the reviews
   took, the time from opened to merged, and the finding issues filed. It also checks that
   Decided holds every must-fix's rule and every answer from the owner. The description
   becomes the merged commit's message unchanged, so a later five-whys pass can measure
   whether rounds converge and `git blame` on a line reaches its reason.

## Findings and root causes

A finding fixed where it was seen tends to come back somewhere else. So the findings that
aren't must-fixes are collected, and fixed at the cause several of them share.

1. **One issue per finding.** Search the open issues first: a duplicate gets a comment there.
   Otherwise file it with the finding form: `type:finding`, `needs-5whys`, an area, a severity
   and a reach, and a body that names the PR it came from, where it was seen, how to see it
   and its scenario. A `reach:contrived` finding, one only constructed inputs reach, is not
   filed: the PR's Findings line lists it as "contrived, not filed". A finding that a
   recorded decision settles is not filed either: one against the owner's decision is put to
   the owner with the decision quoted ("reopen it?"), and one against an agent's decision is
   filed naming it. Agents use the `file-finding` skill.
2. **Five whys** run when ten or more `needs-5whys` issues are open, and before each release
   (agents: the `root-causes` skill). A pass reads every open `needs-5whys` and `candidate-root`
   issue together (the ten-issue trigger counts only `needs-5whys`). First a triage gives each
   untriaged finding a reach label, if it has none. A `reach:contrived` one is closed as not
   planned with "Not reachable in use: <why>.", keeping its reach label and not `wontfix` (that
   is for ideas decided against), and goes no further.
   - A finding explained by an **existing open `type:root`** is always added to its checklist.
   - A **new `type:root`** built from finding issues (counting both `needs-5whys` and earlier
     `candidate-root` findings) is filed when the cause repeats: **3 or more findings**,
     **2+ findings that include `sev:room` or `sev:operator`**, or **1 finding with
     `sev:room` and `reach:normal`**. The bar applies only to new roots built from finding
     issues; a `cause:process` root found from how the work went is filed as before.
   - **Any other cause** below that bar moves from `needs-5whys` to `candidate-root` with a
     comment naming the candidate cause, so it does not re-trigger the ten-issue gate and is
     re-checked in the next pass. Any change to the findings pipeline's state labels moves
     every open finding to the new labels in the same PR.
   Each new `type:root` gets an area and one `cause:` label (`scripts/labels.sh` says what each
   means); its body holds the chain, the fix at the root, a small first step, and a checklist
   of the findings it explains. Each rooted finding is then closed as a duplicate of its root,
   with the `rooted` label (removing `needs-5whys` or `candidate-root`), or closed with the
   reason it doesn't hold on `main`.
3. **Ranking.** Root causes are ranked in the [roadmap](docs/ROADMAP.md#root-causes), and
   labelled `scheduled` once there; the first is next. A finding scores its severity's points
   times its reach's weight. The worst severity scores as many points as there are levels, the
   least 1 (3, 2 and 1 for three). The weights are 2 for `reach:normal`, 1 for
   `reach:unusual` and 0 for `reach:contrived`. A root's score is the sum over its open
   (unticked) findings (a box is ticked only once its fix is on `main`), and the higher score
   ranks first. A tie goes to the root with the most severe open finding, then to the one
   with more open findings, then to the older issue. Roots with no scored finding
   (usually `cause:process`, found from how the work went) rank after every scored root, the
   one seen in more PRs first, then the older issue. Each release fixes at least one
   ([Releasing](#releasing)).
4. **A root's fix** is an ordinary PR. It writes the rule that keeps the class away as one
   line in the design document the design review reads ([ARCHITECTURE.md](ARCHITECTURE.md),
   or [docs/DESIGN.md](docs/DESIGN.md) for the app's look), and where a check can express the
   rule (a compiler or linter rule, a type, a test or a CI grep that fails the next time the
   cause appears) it adds that check to CI in the same PR and marks the line **(check)**.
   Until a line's root is fixed, the line covers only what a PR adds. Before its issue is
   closed, the fixer checks each finding on its checklist against `main`.
5. **Working a finding on its own.** Nobody fixes a finding issue directly unless it has the
   worst severity, `sev:room`, and `reach:normal`. Every other finding waits for its root.

## Running Lantern off your desktop

Lantern reaches the desktop through whatever environment it starts in: the Wayland display
(its windows, the stage fullscreen), Hyprland (it reads and moves real outputs), the session
bus (with a stage up it asks the desktop to stay awake and hold notifications), the sound
output, and your own config, shows and cache. So the app, its tests and `scripts/e2e.sh` never
run in the environment you, or an agent, were given. They run through `scripts/isolated.sh`:

    scripts/isolated.sh [--display headless|none] [--keep] -- <command...>

It gives the command a home, a bus that isn't there, a null sink for the sound and, with
`--display headless`, a headless sway with a stage and a dashboard output (the default, `none`,
is no display at all). After the command it proves the run stayed off: your own Lantern folders
are unchanged, and no `app.log` in the run folder says the app reached a session bus (it logs
the outcome once, when the projector is first in use). It exits 3 when the proof fails, and
keeps the run folder. Its header says what each setting is for, and is the one place they are
written.

Still yours inside it: `XDG_RUNTIME_DIR`, `TMPDIR`, `SSH_AUTH_SOCK`, `XDG_CURRENT_DESKTOP`,
and `LANTERN_CONFIG` if you set one. The phone remote binds loopback only when `ISOLATED_RUN`
is set.

`lantern --version` and `lantern --help` answer and exit without reading config or data; any
unknown argument exits 2 before touching the host.

**Tests.** `scripts/isolated.sh -- cargo test -p lantern-app` (or `--workspace`): the app's
unit tests skip the bus, service hooks and Hyprland, while the stage's cache and the phone's
data folder still come from the environment.

**Scripted.** `scripts/e2e.sh <script> <outdir>` builds the app, runs it on two headless
outputs, follows a script from `scripts/e2e/` and screenshots both windows at every `shot`;
its header says the rest, and the options. It gives the app a home and a display of its own,
but passes the bus and the sound output through, and without sway it quietly uses your
Hyprland. So it runs through `isolated.sh`, with sway forced:

    scripts/isolated.sh --keep -- sh -c \
        'E2E_COMPOSITOR=sway scripts/e2e.sh scripts/e2e/dashboard.script "$ISOLATED_RUN"/e2e/dashboard'

A prebuilt binary, such as CI's `lantern-linux` artifact, runs with
`E2E_NO_BUILD=1 E2E_RELEASE=1`, its binaries in `<dir>/release/` (made executable again:
artifacts lose the bit), and `CARGO_TARGET_DIR=<dir>`. Then read `<outdir>/app.log` and the
screenshots; `isolated.sh` checks the log's bus line itself.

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

**By hand.** Keys, focus and timing are checked with real keys:

    scripts/isolated.sh --display headless --keep -- sh -c 'echo $$ >"$ISOLATED_RUN/app.pid"
        LANTERN_CONFIG=scripts/e2e/config.toml exec target/debug/lantern 2>"$ISOLATED_RUN/app.log"'

`LANTERN_CONFIG` gives it the scripts' library. Other shells drive it after sourcing
`$ISOLATED_RUN/env.sh`, and stop it with `kill $(cat "$ISOLATED_RUN/app.pid")`; agents do so
with the `run-lantern` skill.

## Releasing

Versions follow [Semantic Versioning](https://semver.org/). Every crate
shares the one version in `[workspace.package]`.

Each release fixes at least one root cause: a `type:root` issue closed as completed since the
last tag. `scripts/release.sh` checks it with `scripts/release-root-check.sh`, and names those
it finds in the release commit. A release that can't wait for one runs with
`--urgent "<reason>"`, and the reason, which can't be blank, is written into the release commit
instead.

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
