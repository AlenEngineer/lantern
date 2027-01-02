# Contributing

Thanks for helping. This is a small project, so the rules are few but they matter. This file
is the one place the rules for changes, issues and releases are written; the other docs and the
agents' skills point here.

## Before you start

- Read [ARCHITECTURE.md](ARCHITECTURE.md). If your change doesn't fit the
  design described there, open an issue first so we can discuss it.
- New *sources* (a Bible API, a hymnal, a stock-photo site...) are the
  easiest and most welcome contributions. See "Writing a new source" in the
  architecture document.
- An idea may already be planned, decided or turned down. [AGENTS.md](AGENTS.md#where-to-look)
  lists where each answer is, in the order to look, for people and agents alike.

## Issues and labels

Every issue but the [`Cooldown`](#what-comes-next) one has one type: `type:bug` (it doesn't do
what the guide or the code says), `type:feature` (something new), `type:finding` (noticed by a review or an agent, and not fixed
on its PR) or `type:root` (a root cause found by five whys). The issue forms set it. Findings
and root causes also get an area, findings a severity and a reach, and root causes a cause.
Whoever files the issue sets those labels, the same as the form's answers (for a review's
finding, the severity and reach its round's check gave: step 6 below, Rounds); the triage that
starts the next [five-whys pass](#findings-and-root-causes) checks them, and sets any the filer
couldn't. `scripts/labels.sh` is the one list of labels and what each means, severities and
reaches worst first: read them there, change them there, then run it.

An idea or feature decided against is closed as not planned with a one-line reason and the
`wontfix` label, never silently, so whoever has it next finds the answer.

| To see | Run |
|---|---|
| Issues with no type yet | `gh issue list --search '-label:"type:bug" -label:"type:feature" -label:"type:finding" -label:"type:root"'` |
| Bugs, features | `gh issue list --label type:bug`, `gh issue list --label type:feature` |
| Findings waiting for five whys | `gh issue list --label needs-5whys` |
| Findings whose cause is below the bar for a root (step 2), read again each pass | `gh issue list --label candidate-root` |
| Root causes not ranked yet | `gh issue list --label type:root --search '-label:scheduled'` |
| Root causes ranked (listed newest first: the ranked order is only in the [roadmap](docs/ROADMAP.md#root-causes)) | `gh issue list --label type:root --label scheduled` |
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
  `.github/workflows/areas.yml`, when CI starts, or within hours if CI can't (a merge
  conflict). It only adds; a wrong one is taken off by hand. No check fails on an area or a
  scope.
- A new file or directory, or a moved one, goes into an area's paths in the same PR, or onto
  the unmapped list in `scripts/labels.sh` with the reason it is in no area:
  `scripts/check-labels.sh` fails on a tracked file that is in neither, and on a path that
  matches no file.

## What comes next

Planned features come first. Root causes are fixed when a feature needs them, or in a cooldown
between features. Agents apply this section with the `whats-next` skill.

Set by the user on 2027-01-01: "yes", asked to confirm ship mode as the default (planned features,
and only the roots that block them), below a safety floor (open PRs, questions for the owner,
`sev:room` at `reach:normal`, data loss, security), with work on the workflow left for the
cooldown unless it blocks a merge. Also set by the user on 2027-01-01, each marked (owner):
"yes to both." ([#688](https://github.com/AlenEngineer/lantern/pull/688#issuecomment-8297658927)).
Everything else here was chosen by agents, and is marked (agent). The section says what to take
up when the owner hasn't said (agent).

**The safety floor** goes ahead of everything else, always, in this order (agent):

1. An open PR is finished. A draft, or one the owner put on hold, waits.
2. A question that waits for the owner is asked.
3. A problem that can't wait is fixed: a finding that may be worked on its own
   ([Findings and root causes](#findings-and-root-causes), step 5), or a `type:bug` that can lose
   or miswrite a user's data, is a security hole, or can hurt a service: it changes what the room
   sees, loses or misdirects a press, or stops the operator from running the service (agent).
4. A five-whys pass that can't wait (step 2 there) is run. The direct fix of a `sev:room`,
   `reach:normal` finding goes before it, though the pass will then seldom be needed here (owner).

**Ship mode** is the default. What comes next is a slice of a planned feature: an open
`type:feature` issue, or an item in any section of the [roadmap](docs/ROADMAP.md) but *Root
causes* and *Development* (agent). A feature already started is finished before a new one starts,
and the owner picks the new one, since the roadmap doesn't rank features (agent).

- Before its first slice, a feature gets a map: the open root causes that block it, and its
  slices in order (agents: the `map-feature` skill). It is mapped once the map is a comment on
  its `type:feature` issue that starts with `## Feature map`, so a roadmap item gets an issue
  first (agent).
- Each slice's PR, also one that fixes part of a root, says `Part of #<the feature>, slice <n>`
  in its description, and the last slice's `Closes #<the feature>, slice <n>`. A feature is
  started once such a PR is open or merged, and its next slice is the first in the map with
  neither (agent).
- A root goes ahead of a feature only when it blocks it, and then only the part the feature needs.
  It blocks when the map names the code the feature has to go through (`file:line`) and what goes
  wrong if the feature is built on it as it is (agent).
- A root the feature can be built without, at a cost, is friction: the map gives the cost of each
  way, and it goes first only if the owner picks that (agent). No other root goes ahead of a
  feature, whatever its rank: a `sev:room`, `reach:normal` box on an open root waits for the
  cooldown too, unless the map shows that the root blocks the feature (owner). So does a box that
  can lose data or is a security hole (agent).
- Findings on a feature's PR are filed as always. They change what comes next only through the
  safety floor (agent).

**Cooldown mode** runs when the owner asks for it, until they end it, and before each release,
until the release is out (agent). It holds while an issue titled `Cooldown`, opened from the
owner's account, is open, and never otherwise (agent). Whoever the owner tells opens it, with the
owner's words and whether it is for a release, comments there when the five-whys pass is done, and
closes it at the end. It is the one issue with no type (agent). In a cooldown, this comes next,
in order:

1. A five-whys pass, one per cooldown (agent).
2. Every `type:bug` the safety floor left (agent).
3. Before a release: the release itself ([Releasing](#releasing)), as soon as
   `scripts/release-root-check.sh` finds a root fixed since the last one. Until it does, or when
   the owner wants one or two more first, the top root (agent).
4. The root causes in their ranked order ([Findings and root causes](#findings-and-root-causes),
   step 3). A cheap prerequisite, an open root marked `Unblocks:`, goes before the roots it names,
   and a root with a fix already open is skipped (agent).
5. The rest of the work on the workflow (agent).

**Work on the workflow** is `cause:process` roots, the roadmap's *Development*, and changes to this
file, the skills or the scripts that nobody asked for (agent). It waits for cooldown mode. In ship
mode it goes ahead of a feature only when the fault stops PRs from merging, or when the root
blocks the feature (agent).

## How a change gets merged

One request is one PR, squash-merged. `main` takes no direct pushes: a ruleset requires a PR
with the `check` job of `.github/workflows/ci.yml` (it waits for every CI job) and the
`changelog entry` check passing. Agents run the whole sequence below with the `ship` skill.

1. **Order.** [What comes next](#what-comes-next) says which work to take up. Planned work, and
   the root causes ranked for fixing, are in [docs/ROADMAP.md](docs/ROADMAP.md). Say in the PR if
   it depends on another PR.

   Before work starts, the owner agrees to its size: the expected lines (±), the new commands
   or contract fields, the change a user would see, and the smallest fix a user would notice
   beside it. At about twice the lines, or when the work needs something the estimate didn't
   name, stop and ask again. When it is must-fixes that push a PR past twice its estimate, stop
   and ask only if they add something user-visible or a new field; otherwise go on, and report
   it. Set by the user on 2026-12-30: "let's get all of the above fixed" (#668, Decided).

   The PR's Size line holds the estimate and GitHub's current count, or says that none was
   agreed: `Size: estimated 150–220 (±60) lines; now +438 −140`, or
   `Size: none agreed; now +438 −140`. When the added lines pass twice the range's top (the ±
   left out), it ends with one of these:
   - `; owner: <link>`, a link to the owner's answer, plain or Markdown;
   - `; must-fixes only, nothing user-visible, no new field`, when only must-fixes pushed the PR
     past it, and they add neither.

   These forms are written only here, and the line may wrap.
2. **Branch** from `main` as `feat/`, `fix/`, `docs/` or `chore/` and a topic, and keep each
   commit focused. [Areas and scopes](#areas-and-scopes) says how the topic and each commit's
   message are named.
3. **Check locally what you touched**: `cargo fmt --all`, then
   `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo test -p <crate>` for each
   crate you changed (`--workspace` when you changed something many crates use), and
   `bun run --cwd ui check && bun run --cwd ui build` for `ui/` changes. For docs and comments,
   `scripts/check-docs.sh`, and for Rust doc comments also (once `ui/` is built)
   `RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links" cargo doc --workspace --no-deps --document-private-items`.
   A change to the app's screens is checked by hand in the real app, and Verification says what
   was looked at: the scripted run, `scripts/e2e.sh`, is temporarily unavailable on Tauri, so list it as not
   checked. The app and its tests run
   [off your desktop](#running-lantern-off-your-desktop). CI runs the
   full suite: `ui/` type-check and build, the whole Rust workspace on Linux, the app on
   Windows, and the engine crates (everything but `lantern-app`) on Windows. macOS runs the
   engine crates each night and before a release (`.github/workflows/macos.yml`), not on a PR.
4. **Update `CHANGELOG.md`** under *Unreleased*: CI requires a new line there for any change
   under `crates/`, `sources/` or `ui/`. If users or extension authors wouldn't notice it (a
   refactor, tests), add the `no-changelog` label to the pull request instead; that re-runs
   only the changelog check.
5. **Open the PR** from the template (`.github/pull_request_template.md`), describing *why*,
   not only what. The title is one line a user would understand, because the release notes
   are written from the titles. A user-visible change updates the README in the same PR.

   Verification holds results, not promises, before the reviews start, so the reviews read
   them. The reviews wait for a run the PR's claim rests on, so one long run doesn't cost two
   rounds. Any other run still going is listed as not checked, with why. Each result is in
   Verification itself, or in a comment it links, as the numbers or log lines that show it
   and the commit it ran on, not only a path on one machine. A run another thread or agent
   owns counts only once its result is there. A later commit that touches what a result
   covers runs it again or lists it as not checked.

   Verification also names, for each behaviour that Change or Decided promises, the test that
   fails without it, or says "not tested" and why. When the PR adds more than 0.40 test lines
   for each production line, it says what it pruned, or why nothing could go. Set by the user on
   2026-12-30: "let's get all of the above fixed" (#668, Decided).

   For each test a PR deletes, Verification names the test that holds its behaviour now, or says
   the behaviour is gone and who decided. Set by the user on 2026-12-30: "yes to all your
   five-whys recommendations" (#682, Decided). A renamed test counts as deleted (agent). Each is a
   list item in one of these forms, written only here; tests with the same answer can share one
   (`` Deleted `a`, `b`: ``), and it may wrap. `scripts/merge-gate.sh` looks for these before the
   merge, and its header says which tests it sees.
   - ``- Deleted `old_name`: held by `new_name` ``, or by a script, named by its path
   - ``- Deleted `old_name`: gone, owner: <link>``, a link to the owner's answer
   - ``- Deleted `old_name`: gone, agent: <why>``, when it isn't the owner's call (step 6)

   Whoever wants a heavy build or run (a second release build, a benchmark), author or
   reviewer, first says what it would settle and about how long it takes, and skips it when a
   build or result already there settles that.
6. **Reviews by different agents, none of them the PR's author**, one per lens, posted on the
   PR. Two run on every PR: behaviour (CI's release build, the `lantern-linux` artifact,
   against main's, trying to break what the PR claims) and design (the repo's
   `design-reviewer` agent, `.claude/agents/design-reviewer.md`, against
   [ARCHITECTURE.md](ARCHITECTURE.md), and [docs/DESIGN.md](docs/DESIGN.md) for the app's
   look). Others run when the diff matches: tests (test files and the test harness:
   `scripts/e2e.sh`, `scripts/e2e/`, `scripts/isolated.sh`; also when the PR deletes a test,
   wherever it sits: an agent's decision, #682), resilience (async, I/O,
   queues, saved state), contract (formats, interfaces, configs, a linked issue), and any in
   `.claude/lenses/`. Each report shows what it checked and the proof, what it tried beyond
   that, and what it couldn't prove. Each reviewer reads the PR's description and every
   comment on it. It writes each finding's scenario: who is hurt, and the steps that reach it
   in use (`scripts/labels.sh`, above the `reach:` lines), with what someone is doing when it
   happens. It says whether each finding is about the PR. It sets no severity or reach and
   doesn't say what blocks: the round's check does both (Rounds). Findings are sorted so:
   - **About the PR**: a line it adds or changes, its title or description, or a behaviour it
     claims or changes, even when an older bug is what breaks it. A reviewer reads the whole
     function or file a changed line is in, but a flaw in its unchanged lines is about the PR
     only when the change makes it worse or it breaks such a behaviour.
   - **Must-fix**: a finding about the PR that needs nothing on the list below of what the app
     can't make today (agent), and is one of these:
     - **The claim.** In ordinary use of what the PR changes (`reach:normal`), or in the fault
       its claim is about, the PR doesn't do what its title or description says; or, at any
       reach, one of them says something untrue. At any severity.
     - **Data.** It can lose or miswrite a user's data or work, at any reach but `contrived`.
     - **A decision.** It goes against a recorded decision (AGENTS.md, "Where to look")
       without saying so.
     - **Worse than `main`, for the room or the operator.** The PR makes something worse than
       on `main`, or leaves a doc wrong or incomplete about what it changes, and the finding
       is `sev:room` at `reach:normal` or `reach:unusual`, or `sev:operator` at
       `reach:normal` (3 or more by the score of
       [Findings and root causes](#findings-and-root-causes), step 3). For performance, only
       when measured in a release build it breaks a stated budget, worsens complexity such as
       O(n) to O(n²), or adds noticeable latency — e.g. ≥10–15 ms on an interactive action or
       ≥10% on a hot batch path (set by the user on 2026-12-29: "this seems more sensible" /
       "yeah please change that wording").

     Every other regression (`sev:operator` at `reach:unusual`, and any `sev:dev` one outside
     the claim) is filed, as every other finding is. Set by the user on 2026-12-31: "all four,
     draft the wording." / "yes to one decider, go ahead and make the edits"; that a failed
     claim about a fault blocks, on 2027-01-01: "yes to both"
     ([#686](https://github.com/AlenEngineer/lantern/pull/686#issuecomment-8294324374)); that an
     untrue sentence blocks at any reach, on 2027-01-01: "both sentences are mine"
     ([#686](https://github.com/AlenEngineer/lantern/pull/686#issuecomment-8296619976)).

     One exception: a `reach:unusual` regression first found after round 3 that can't lose or
     miswrite data may be filed, as every other finding is, instead of blocking the merge (set
     by the user on 2026-12-28: "yes to all", cold-lava CM6 wave retro, T3 thread d155167c).
     The check may then say that it doesn't block (agent). A must-fix is dealt with in one of
     three ways:
     - Fixed on the PR as new commits, at its cause: the rule it breaks, on every path that
       reaches it, not only the case the review saw. A second must-fix on the same operation
       isn't patched again. It gets the one premise check the operation is allowed, which
       names the fact being guessed and who owns it, and the operation is reshaped to go
       through one function that holds the rule. If another must-fix follows on the same
       operation, stop and ask the owner **only** when the reshape isn't converging (genuinely
       stuck or guessing) or fixing/skipping requires a real product or contract tradeoff
       (narrowing a promise, changing user-facing behavior, or accepting a limitation); if the
       fix is clear, small, and strictly better with no tradeoff, apply it and keep moving
       without pausing for a rubber stamp. Set by the user on 2026-12-30 ("I'm not liking this
       workflow, it is asking of my opinion when the better answer it already knows" / "yes,
       update it").
     - Shown wrong in a PR comment.
     - Settled by the owner's answer, when it needs their call.
   - **The owner's call.** A must-fix, or any choice the PR makes, needs it when it would
     change what the product does or promises its users (its formats and interfaces included)
     beyond what the owner asked for, or reverse a decision of theirs. So does a must-fix
     whose handling would leave a regression or another known cost in place. The PR waits for
     the answer, which is posted on it in the owner's words, recorded in Decided, and settles
     the finding: "accept it as is" needs no commit, and "later" files it as a finding. No
     later round raises it again unless a later commit makes it worse.
   - **What the app can't make today.** A finding that needs one of these is `reach:unusual`
     at most and never a must-fix. It goes on the issue named here, as a box. A box for one
     that can lose or miswrite data says so (agent). The PR that lets the app make one takes
     it off this list, and its review covers those boxes.
     - A step's second item (`CHANGELOG.md`, Removed: "Giving a step a second item, for
       now"). Boxes on #678. Set by the user on 2026-12-30: "yes, stop counting second-item
       findings as must-fix".
     - A step's fade-in or fade-out, which no release could set. Boxes on #569. Set by the
       user on 2026-12-30: "yeah, sure.", asked "should step-fade findings stop counting as
       must-fix too?"
   - **Calls the owner can overturn.** Every other choice is the author's: it goes in Decided
     as (agent) and stands until overturned. One that knowingly leaves something wrong, or
     asks the owner a question still unanswered at the merge, also gets an issue, linked from
     its line in Decided.
   - **Every other finding**, about the PR or not: a small, localized non-must-fix on lines the
     PR itself adds or changes (a doc typo, a missing re-export, a one-line nit, splitting a
     helper the PR just added) may be fixed alongside a must-fix round instead of being filed,
     and listed in the PR's Findings line as `fixed in round N: <one line>` so the class stays
     visible. Only rounds that already have a must-fix do this, so a zero-must-fix round still
     merges immediately. Everything else — wider refactors and anything outside the PR's new
     lines — is never fixed on the PR; it is filed as
     [Findings and root causes](#findings-and-root-causes) says, and listed in the PR's
     Findings line.
   - **Rounds.** A round is all reviews for the PR (behaviour, design, and each other lens the
     diff matches) of one commit, the PR's head when the round starts, and each report names
     it. Nothing is pushed until all reports for the round are in; a push before that voids
     the round. The rerun is a new round: it covers the lines changed since the last
     non-voided round (or the whole PR when there is none), and findings from a voided round's
     report count as earlier-round findings. Each report is saved to a file as soon as it
     comes in, then posted.

     Once every report of a round is in, and before anything is fixed or filed, one more agent
     checks the round's findings together (agents: the `sort-findings` skill). It is new, and
     reviewed nothing in this round. It marks duplicates `same as <ID>`. It alone sets each
     finding's severity and reach, by `scripts/labels.sh`, and says which ones the must-fix
     rule blocks. For each finding that blocks, and each one whose reviewer could write no
     steps, it writes the steps that reach it, from the code and the app's controls, or says
     why there are none. A finding that can lose or miswrite data it never lowers: it writes
     its doubt, and the finding still blocks, unless it needs something on the list of what the
     app can't make today (agent). "Never lowers" means that, in doubt between two reaches, it
     takes the one that blocks. A data-loss finding nobody can write steps for is `contrived`,
     with the reason written in its row. It adds no finding of its own. Its report is posted as
     the round's `R<n>-S` and opens the round's rows in the finding ledger. Its labels are the
     ones the fix, the filing and a root's checklist use. A round with no finding to check, an
     `X` one (below) included (agent, coordinator), needs no check. Something seen outside a
     review, by whoever runs the flow or by the author, gets the same check before it goes into a
     fix when it is in lines a round has read. In lines no round has read yet, before round 1 or
     pushed after the last round, it is fixed without a separate check, since the next round
     reads them. Set by the user on 2026-12-31: "yes, update the draft with the wider version." /
     "yes to one decider, go ahead and make the edits"; that a data-loss finding without steps is
     `contrived`, on 2027-01-01: "yes to both"
     ([#686](https://github.com/AlenEngineer/lantern/pull/686#issuecomment-8294324374)); which
     reach it takes in doubt, on 2027-01-01: "both sentences are mine", and lines no round has
     read: "yes, fix it without a separate check"
     ([#686](https://github.com/AlenEngineer/lantern/pull/686#issuecomment-8296619976)).

     From agents (#686): a void round needs no check, since its rerun covers its findings. A
     finding seen outside a review that needs the check gets the letter `X` in its ID and no
     report of its own. It belongs to the last round that isn't void: its check is one more
     `R<n>-S` of that round, on that round's commit, which holds every line a round has read and
     nobody has changed since. A void round hasn't read its lines. While a round runs, the lines
     of its commit count as read, and the finding waits for that round's check. The behaviour
     review re-checks it, as if it were its own.

     A round starts once CI's Linux jobs and the `lantern-linux` build
     have passed on its commit. Round 1 reviews the whole PR. When a round has must-fixes, once
     all are dealt with, push any fixes and run all reviews again. One exception: when all of a
     round's must-fixes were only in the PR's description or settled by the owner's answer
     (agent), and nothing is pushed, each is
     re-checked only by the lens that raised it, on the same commit, not by a full round. Set by the user on 2026-12-30:
     "let's get all of the above fixed" (#668, Decided). From round 2 each review checks
     that findings from its own earlier rounds were dealt with (each lens
     re-checks its own), reviews the lines changed since the last non-voided round (or the
     whole PR when there is none), and raises anything in the PR it believes the must-fix rule
     would block; nothing else.

   A pushed branch is never rebased or force-pushed; bring `main` in with a merge commit. A
   clone with a `merge=union` driver for `CHANGELOG.md` merges cleanly where GitHub still
   reports a conflict, so after another PR merges, check this one's mergeability on GitHub.
7. **Merge** with a squash once CI is green, a round has no must-fix by its check, or had no
   finding to check (a must-fix that its lens has re-checked on the same commit, where Rounds
   allows that, no longer counts), and every
   finding of every round has ended in the PR's finding ledger, one comment with a row per
   finding (the `ship` skill has its form). It ends as `fixed` (a later round, or that re-check, checked
   it), `shown wrong`, `owner's call` (with a link to their answer), `filed #N`, `decided` (a
   recorded decision settles it, linked), `contrived`, or `same as <ID>`. One that is missing
   or still `open` blocks it. No one else has to approve it. The owner can say "hold" on any
   PR, and then it waits. Before merging, re-check every finding issue filed, commented
   on or added to a root's checklist in earlier rounds against the final head: close any that
   later commits fixed (`not planned`, removing the status label it held, commenting `Doesn't
   hold on main at <sha>: <what was checked>.`), and update moved file/line references to the
   final head. A checklist box a later commit fixed is ticked once the fix is on `main`. Read
   the description and the PR's comments once more: neither promises anything still to come.
   Then whoever merges (for agents, the `ship` flow) fills in the end of the description's
   Reviews section: how many rounds the reviews took, the commits after the last round, each
   with why no review needs to see it (a merge of `main`), and the finding issues
   filed. It also checks that Decided holds every must-fix's rule and every answer from the
   owner. Last, run `scripts/merge-gate.sh <PR>`: its header says what it checks, and the rest of
   this step stays with whoever merges. It applies to every PR opened from the template, and none
   of those merges while it fails. It doesn't apply to a release PR, whose description is its
   release commit's message ([Releasing](#releasing), step 3). The description becomes the merged commit's message
   unchanged, so a later five-whys pass can measure whether rounds converge and `git blame` on
   a line reaches its reason.

## Findings and root causes

A finding fixed where it was seen tends to come back somewhere else. So the findings not
fixed on their PR are collected, and fixed at the cause several of them share.

1. **One issue per finding.** Search the open issues first: a duplicate gets a comment there,
   and one that an open `type:root` already explains goes on that root's checklist with its
   severity and reach labels, never only in a comment. A box carries the labels a round's check
   gave it. A finding no check has read (one seen in passing, outside a review) is filed as its
   own issue with `needs-5whys` even when an open root explains it, so the next pass's triage
   reads its labels before it reaches a root. To file one, use the finding form,
   or from a shell `scripts/file-finding.sh`, which reads the title from a file and checks
   the labels against `scripts/labels.sh`:
   `type:finding`, `needs-5whys`, an area, a severity and a reach, and a body that names the PR
   it came from, where it was seen, how to see it and its scenario. A `reach:contrived`
   finding, one only constructed inputs reach, doesn't count: it is not filed, and the PR's
   Findings line lists it as "contrived, not filed". One filed all the same is closed as not
   planned with "Not reachable in use: <why>.", keeping its reach label and not `wontfix` (that
   is for ideas decided against). A finding that a recorded decision settles is not filed either
   (unless the owner answered "later"): one against the owner's decision is put to the owner
   with the decision quoted ("reopen it?"), and one against an agent's decision is filed naming
   it. Agents use the `file-finding` skill.
2. **Five whys** (agents: the `root-causes` skill).

   **When it runs.** A pass opens each cooldown, so one runs before each release
   ([What comes next](#what-comes-next)). In ship mode a pass that is due waits for the cooldown
   and needs no waiver (agent), unless a finding that is `sev:room` and `reach:normal` waits too
   (`gh issue list --label needs-5whys --label sev:room --label reach:normal`): then it can't
   wait, and runs now. Set by the user on 2027-01-01: "yes", asked to confirm five whys as a gate
   before a release or in a cooldown, not in the middle of a feature, with that exception. A PR
   that fixes such a finding goes before the pass all the same. Set by the user on 2027-01-01:
   "yes to both." ([#688](https://github.com/AlenEngineer/lantern/pull/688#issuecomment-8297658927)).
   So does a PR for anything else in item 3 of the safety floor (agent).

   `scripts/five-whys-check.sh` says whether a pass is due. It reads the open `needs-5whys`
   issues, and any one of these is enough:

   | Signal | `due` | `overdue` |
   |---|---|---|
   | Score: each finding's severity points times its reach weight (step 3; missing severity or reach defaults to 1), summed | 20 | 30 |
   | Findings in one `area:` | 4 | 6 |
   | Age of the oldest `sev:room` or `sev:operator` finding | 7 days | 14 days |
   | Findings in all, as a backstop | 20 | 30 |

   Set by the user on 2026-12-30: "hardcoding the threshold for 5whys to 10 is kinda strange,
   I think this should be a smarter system" / "yes please". A pass reads every open
   `needs-5whys` and `candidate-root` issue together. Only the owner waives a
   pass that is due, and the waiver, in the PR's Decided, quotes their whole sentence word for
   word and names the PRs it covers. For any other PR the pass is still due. Set by the user on
   2026-12-28: "yes to all" (cold-lava CM6 wave retro, T3 thread d155167c). First comes a
   triage, done by whoever runs the pass: each `needs-5whys` issue holds one finding (a bundle
   is split into one issue each), and its area, severity and reach labels fit what
   `scripts/labels.sh` says, the wrong ones corrected and the missing ones set. A new agent
   that found none of them checks the severities and reaches (agents: the `sort-findings`
   skill). A `reach:contrived` one goes no further (step 1).
   - A finding explained by an **existing open `type:root`** is always added to its checklist.
   - A **new `type:root`** built from finding issues (counting both `needs-5whys` and earlier
     `candidate-root` findings) is filed when the cause repeats: **3 or more findings**,
     **2+ findings that include `sev:room` or `sev:operator`**, or **1 finding with
     `sev:room` and `reach:normal`**. The bar applies only to new roots built from finding
     issues; a `cause:process` root, found from how the work went, is filed without meeting
     it.
   - A cause that a **closed `type:root`** already names gets no new root: tick any stale
     boxes on the closed one, then reopen it if its new findings meet that bar by themselves.
     Otherwise each waits as `candidate-root`, and its comment names that closed root. Set by
     the user on 2026-12-28: "go aheadwith the 4 of em" (cold-lava five-whys pass). A reopened
     root is ranked again like a new one (step 3), and loses `scheduled` until it is.
   - **Any other cause** below that bar — or a finding whose chain ran out of evidence — moves
     from `needs-5whys` to `candidate-root` with a comment naming the candidate cause or what
     evidence is missing. It no longer counts toward `five-whys-check.sh`'s due
     signals, and each later pass reads it again, so later findings with the same cause can
     lift it over the bar. Any change to the findings pipeline's state labels moves every open
     finding to the new labels in the same PR.

   Each root has an area and one `cause:` label (`scripts/labels.sh` says what each means).
   Its body holds the chain, the fix at the root, a small first step, and a checklist of the
   findings it explains. Each rooted finding is then closed as a duplicate of its root, with
   the `rooted` label, or closed with the reason it doesn't hold on `main`. Closing a finding,
   for whatever reason, removes the status label it held (`needs-5whys` or `candidate-root`).
3. **Ranking.** Root causes are ranked in the [roadmap](docs/ROADMAP.md#root-causes), and
   labelled `scheduled` once there; the first is fixed first when
   [What comes next](#what-comes-next) calls for a root. A finding scores its severity's points
   times its reach's weight. The worst severity scores as many points as there are levels, the
   least 1 (3, 2 and 1 for three). The weights are 2 for `reach:normal`, 1 for
   `reach:unusual` and 0 for `reach:contrived`, until triage closes it.

   A root has two scores, each a sum over its open (unticked) findings (a box is ticked only
   once its fix is on `main`): one for the room and the operator (`sev:room` and
   `sev:operator`), and one for developers (`sev:dev`). The higher room-and-operator score
   ranks first. A tie goes to the higher developer score, then to the root with the most
   severe open finding, then to the one with more open findings, then to the older issue. So
   a root with only developer-facing findings ranks after every root that hurts the room or
   the operator, and is fixed when the owner picks it. Set by the user on 2026-12-31: "all
   four, draft the wording." / "yes to one decider, go ahead and make the edits".

   Roots with no scored finding
   (usually `cause:process`, found from how the work went) rank after every scored root, the
   one seen in more PRs first, then the older issue. `scripts/five-whys-check.sh --rank` prints
   the roadmap's list from the open roots. Each release fixes at least one
   ([Releasing](#releasing)).

   Before a minor or major release, or after a major rewrite or wave of root closures, run a
   read-only roots audit (`root-causes --scope roots`) over all open and closed `type:root`
   issues plus the roadmap against `main` to prune stale roots, correct ticks, spot closed+open
   subsystem churn, and mark shared concrete levers with `Unblocks: #A, #B` (without adding a
   meta-root issue tier). Set by the user on 2026-12-30: "yep this seems more thoughtfull,
   please, go ahead and implement these changes".
4. **A root's fix** is an ordinary PR. The PR that finishes it takes the root off the roadmap.
   It writes the rule that keeps the class away as one line in the design document the design
   review reads ([ARCHITECTURE.md](ARCHITECTURE.md), or [docs/DESIGN.md](docs/DESIGN.md) for
   the app's look; a `cause:process` root's rule goes in the step of this file it governs),
   and where a check can express the rule (a compiler or linter rule, a type, a test or a CI
   grep that fails the next time the cause appears) it adds that check to CI in the same PR
   and marks the line **(check)**. Until a line's root is fixed, the line covers only what a
   PR adds. When a fix merges, the fixer ticks what it fixed on the root's checklist and adds
   any finding filed on that PR with the root's cause. Before its issue is closed, the fixer
   checks each finding on its checklist against `main`, and a root closes only when every box
   is ticked or moved to another issue. Set by the user on 2026-12-28: "go aheadwith the 4 of
   em" (cold-lava five-whys pass). The same holds for each leftover that only a comment on the
   root mentions and each "before closing" check in its body: done, or moved to another issue.
   From the 2026-12-30 roots audit, approved by the user that day: "all 5, with your
   recommendations".
5. **Working a finding on its own.** Nobody fixes a finding issue directly unless it has the
   worst severity, `sev:room`, and `reach:normal`, or, at any severity and any reach but
   `contrived`, it can lose or miswrite a user's data or is a security hole. Data and security
   came with the safety floor of [What comes next](#what-comes-next), the reach from agents.
   Every other finding waits for its root.

## Running Lantern off your desktop

Lantern reaches the desktop through whatever environment it starts in: the Wayland display
(its windows, the stage fullscreen), Hyprland (it reads and moves real outputs), the session
bus (with a stage up it asks the desktop to stay awake and hold notifications), the sound
output, and your own config, shows and cache. So the app and its tests never run
in the environment you, or an agent, were given. They run through `scripts/isolated.sh`:

    scripts/isolated.sh [--display headless|none] [--keep] -- <command...>

It starts the command cut off from all of that, then proves the run stayed off, and fails if it
can't. Its header (`scripts/isolated.sh --help`) is the one place that says what each setting is
for, what stays yours inside a run, and what the proof checks and needs.

`lantern --version` and `lantern --help` answer and exit without reading config or data; any
unknown argument exits 2 before touching the host.

**Tests.** `scripts/isolated.sh -- cargo test -p lantern-app` (or `--workspace`): the app's
unit tests skip the bus, service hooks and Hyprland, while the stage's cache and the phone's
data folder still come from the environment.

**Scripted: temporarily unavailable.** `scripts/e2e.sh` and its scripts in `scripts/e2e/` need
a driver inside the app, and the Tauri app has none yet: the old one went with the Iced app.
Don't run it, and don't count it as a check. A follow-up PR brings a driver for Tauri
([roadmap](docs/ROADMAP.md#development)); until then a change to the screens is checked by
hand, as below.

**By hand.** Screens, keys, focus and timing are checked in the real app, with real keys. The
app carries the pages built in `ui/dist`, so build them first, or it shows old ones:

    bun install --cwd ui --frozen-lockfile && bun run --cwd ui build && cargo build -p lantern-app

    scripts/isolated.sh --display headless --keep -- sh -c 'echo $$ >"$ISOLATED_RUN/app.pid"
        LANTERN_CONFIG=scripts/e2e/config.toml exec target/debug/lantern 2>"$ISOLATED_RUN/app.log"'

`LANTERN_CONFIG` gives it a small library of its own, in `scripts/e2e/fixtures`. A prebuilt
binary, such as CI's `lantern-linux` artifact, runs the same way from its own path (made
executable again: artifacts lose the bit). Other shells drive it after sourcing
`$ISOLATED_RUN/env.sh`, and stop it with `kill $(cat "$ISOLATED_RUN/app.pid")`; agents do so
with the `run-lantern` skill. A helper that should stop with the run, such as a recorder, starts
with `scripts/isolated.sh --join <run folder> -- <helper...>`.

## Releasing

Versions follow [Semantic Versioning](https://semver.org/). Every crate
shares the one version in `[workspace.package]`.

Each release fixes at least one root cause: a `type:root` issue closed as completed since the
last release on GitHub. `scripts/release.sh` checks it with `scripts/release-root-check.sh`,
and names those it finds in the release commit. A release that can't wait for one runs with
`--urgent "<reason>"`, and the reason is written into the release commit with any root it did
find; the header of `scripts/release-root-check.sh` says what it refuses.

`scripts/changelog-draft.sh` lists the PRs merged since the last tag. Before a release,
check that *Unreleased* covers each of them, and give it a short paragraph on what matters,
then Added, Changed, Fixed, with anything breaking in bold.

1. Open the [cooldown](#what-comes-next), and close it once the release is out. Run the
   [five whys](#findings-and-root-causes) over the open findings first, and, for a
   minor or major release, the roots audit (step 3 there).
2. On a new branch from an up-to-date `main`, run `scripts/release.sh X.Y.Z` (or
   `scripts/release.sh X.Y.Z --urgent "<reason>"`). It checks for the root fix, sets the
   version, moves the changelog's *Unreleased* entries under `## [X.Y.Z] - date`, and commits.
3. Open a PR from it with `gh pr create --fill`, so its description, which becomes the
   merged commit's message, keeps the roots or the reason. CI's *repo checks* job makes
   sure the version goes up and has its changelog section.
4. Merge it (the merge gate doesn't apply). On `main`, `release.yml` sees the new version,
   runs CI and the macOS checks, tags `vX.Y.Z` and publishes a GitHub release with a Linux and
   a Windows build and that version's changelog notes.

## Code guidelines

- No `unsafe` (enforced by `#![forbid(unsafe_code)]` through workspace lints).
- Public items have doc comments (`missing_docs` warns).
- No panics on user input or I/O errors. Return errors, and skip bad files
  instead of failing a whole scan.
- Tests must not need the network. Mark tests that do with `#[ignore]`.
- Add a dependency only when it pays for itself. Add it to
  `[workspace.dependencies]` and refer to it with `.workspace = true`.
- Error messages are lowercase and have no trailing period.
