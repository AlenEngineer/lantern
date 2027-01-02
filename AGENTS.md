# Lantern, for agents

Lantern is a native, offline-first presentation app for live events: the operator's dashboard,
the audience's stage, plans and live search ([README.md](README.md)). How a change gets merged,
how findings are filed and how releases are made is [CONTRIBUTING.md](CONTRIBUTING.md); the
`ship` skill runs its merge steps.

Never run `lantern`, `cargo test -p lantern-app` (or `--workspace`) or `scripts/e2e.sh` in the
environment you were given: they reach the developer's desktop and data. CONTRIBUTING's
[Running Lantern off your desktop](CONTRIBUTING.md#running-lantern-off-your-desktop) says how,
and the `run-lantern` skill adds what an agent needs.

## What to do next

Asked "what should we do", "what's next" or "where are we", run the `whats-next` skill: it reads
the open PRs, features, findings, root causes and release state live, and recommends by
CONTRIBUTING's [What comes next](CONTRIBUTING.md#what-comes-next). A doc's "next" line or an
earlier session's summary is never the answer alone: check it against the live state.

## Where to look

To answer "is X planned, was X decided, how does X work, why is X like this", look in this
order, and say what each place said:

1. [docs/ROADMAP.md](docs/ROADMAP.md): what is planned, and the root causes ranked for fixing.
2. Open issues: `gh issue list --search "<words>"`, and by type, area or state with the queries
   in CONTRIBUTING's [Issues and labels](CONTRIBUTING.md#issues-and-labels).
3. Closed issues and merged PRs, for what was decided, turned down and why:
   `gh issue list --state closed --search "<words>"`, with `--label wontfix` for the ideas
   decided against, each closed with its reason; `gh pr list --state merged --search "<words>"`,
   and `gh pr view N --comments` for a PR's reviews.
4. [ARCHITECTURE.md](ARCHITECTURE.md): the goals and non-goals, how each part works, the design
   decisions (ADRs), and a [glossary](ARCHITECTURE.md#glossary) with the old names.
5. [docs/DESIGN.md](docs/DESIGN.md): how the screens look.
6. [docs/GUIDE.md](docs/GUIDE.md): how the app behaves, as promised to operators.
7. [CHANGELOG.md](CHANGELOG.md): what shipped when.
8. `git log -S "<text>"`, `git log -L` and `git blame`: when and why the code became what it
   is. Each merged commit's **Decided** section holds the choices its PR made and why.
9. `type:root` issues, open and closed: the structural causes already known
   (`gh issue list --state all --label type:root`).

Together these are the **decision record**. Each decision says who made it: the owner (their
words, or a link to where they said it) or an agent (the run or PR it came from). An agent may
question an agent's decision; an owner's decision changes only when the owner says so.

A new idea goes through these, in this order, before it is proposed, and is then filed with the
feature form. The `propose-idea` skill does both. GitHub Discussions are off here: ideas, and
the talk about them, live in `type:feature` issues.

## In this repo

- Skills (`.claude/skills/`): `file-finding` (one issue per finding, a comment on its
  duplicate, or a checklist item on an open root), `sort-findings` (the one check that labels a
  round's findings and says what blocks, run by an agent that found none of them),
  `propose-idea` (is it planned, decided or turned down; then a feature issue),
  `root-causes` (five whys, CONTRIBUTING's "Findings and root causes", filing `type:root`
  issues), `ship` (CONTRIBUTING's merge steps, from a finished branch to merged) and
  `whats-next` (where the tracked work stands, and what to do next) are the ones to follow
  here. Claude Code runs a
  personal skill before a project skill of the same name, so the global skills of these names
  read the repo's copy first; an older global copy that doesn't, read the repo's by hand.
  `run-lantern` (run the app off the desktop, and prove it) and `map-feature` (what a planned
  feature needs: the root causes that block it, and its slices) are Lantern's alone.
- Agents (`.claude/agents/`): `design-reviewer`, the design review of CONTRIBUTING's step 6.
- Antigravity reads the same skills through `.agents/skills.json`, and the agents through
  `.agents/agents/`, a copy that `scripts/antigravity-agents.sh` writes and CI checks: edit
  `.claude/agents/`, then run the script.
