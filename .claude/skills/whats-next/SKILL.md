---
name: whats-next
description: Show where Lantern's tracked work stands - open PRs, planned features, findings waiting for five whys, the ranked root causes, what the next release needs - read live from GitHub and git, then recommend what to do next by CONTRIBUTING's rules. Use for /whats-next, "what should we do", "what's next", "where are we", "catch me up on the repo", or at the start of a session with no task given. Lantern's copy; the global skill of this name reads it first, and it holds where the two differ.
---

# What's next, for Lantern

The state is read live, every time: never from a doc's "next" line, a memory note or an earlier
session's summary, which go stale. The rules come from `CONTRIBUTING.md` ("What comes next", "How
a change gets merged", "Findings and root causes", "Releasing") and `scripts/labels.sh`. Read
those sections first and apply what they say: this skill adds no rule of its own. This file is
complete on its own: it needs no other copy of the skill.

This skill only reads. It changes nothing on GitHub or in the repo.

## 1. Gather

Run these (add `-L 500` where a list can be long: `gh` stops at 30 by default, so never count
from a list without it):

- **Open PRs and where each stands:** `gh pr list -L 100 --json number,title,headRefName,body,isDraft,statusCheckRollup,updatedAt`,
  and `gh pr view N --comments` for each, to see whether CI is green, which review rounds have
  run, whether a must-fix is open (the `must-fix` entry in the header of `scripts/merge-gate.sh`
  says when one is), and whether its last comments ask the owner something.
- **The mode:** cooldown if this prints an issue, and ship mode if it prints nothing. Its text says
  whether it is for a release, and its comments whether the pass is done:
  `gh issue list --state open --author AlenEngineer -L 500 --json number,title,body,comments --jq '.[] | select(.title == "Cooldown")'`
- **Features:** the roadmap items CONTRIBUTING ("What comes next") counts, and
  `gh issue list --label type:feature --state open -L 500 --json number,title,labels,comments`,
  each with its map, if it has one. The PRs of feature N's slices, to see whether it is started and
  which slice is next:
  `gh pr list --state all --search '"#N" in:body' -L 100 --json number,title,state,body --jq '.[] | select(.state != "CLOSED") | . as $pr | .body | capture("(Part of|Closes) #N,\\s+slice\\s+(?<slice>[0-9]+)"; "gi") | "slice \(.slice): #\($pr.number) \($pr.state) \($pr.title)"'`.
  If a root the map says blocks it has closed since, or the slice's code has changed, say that the
  map needs another look.
- **Findings:** `scripts/five-whys-check.sh` (it only reads) prints `ok`, `due` or `overdue` with
  the score, the fullest area, the oldest severe finding's age and the count; and
  `gh issue list --label needs-5whys --state open -L 500 --json number,labels`,
  counted by `sev:` and `reach:`, with how many have no reach yet (triage not done).
- **Root causes & deferred singletons:** the ranked list in `docs/ROADMAP.md`,
  `gh issue list --label type:root --state open -L 500 --json number,title,labels,assignees`,
  and `gh issue list --label candidate-root --state open -L 500 --json number,title,labels`,
  plus `gh issue list --label type:root --state open --search "Unblocks:" -L 50 --json number,title,body`
  for any cheap prerequisite marked as unblocking higher-ranked roots.
  For each of the first three roots, `gh issue view N --json closedByPullRequestsReferences` lists
  the PRs that say they close it; read their titles to see if one is a fix. That misses a fix
  with no closing keyword, so also read the titles, branches and descriptions of the open PRs
  gathered above: one that says it works on the root ("part of #N"), or whose title or branch is
  about the root's cause, is its fix in progress. A bare mention of the number isn't, so never
  search PRs for it. When open roots hit 0, do not report
  the backlog as clear while worst-severity `candidate-root` findings remain open; list them
  right under root causes.
- **The next release:** run `scripts/release-root-check.sh` with no arguments (it
  only reads) and report what it prints: the roots fixed since the last release, or that there are
  none. Commits since the last release's tag (`gh release view --json tagName -q .tagName`, after
  `git fetch --tags`): `git log --oneline <tag>..origin/main | wc -l`.
- **Direct work:** open findings that CONTRIBUTING ("Findings and root causes", working a finding
  on its own) lets be worked directly, by their labels and, for data and security, by reading them
  (`gh issue list --label type:finding --state open -L 500 --json number,title,labels,body`); and
  open `type:bug` issues, with which of them the safety floor takes.
- **Waiting on the owner:** from the PR comments read above, and
  every comment on every open issue, any question to the owner with no answer after it. Never
  only the most recently updated issues: one bulk relabel pushes a question out of those.
  `gh issue list --search "comments:>0" -L 500 --json number,title,comments --jq '.[] | "#\(.number) \(.title)", (.comments[] | "  \(.createdAt) \(.author.login): \(.body)")'`

Fetch with `git fetch -q` first so `origin/main` is current.

## 2. Decide

Say which mode holds. If the owner asks here for a cooldown, its end or a release, the first
recommendation is to open or close the `Cooldown` issue. Then go down CONTRIBUTING's "What comes
next", the safety floor first and then that mode. The first thing that applies is the
recommendation, and the rest still go in the list.

- **Ship mode:** for a feature with no map, recommend running `map-feature` on it. For a mapped
  one, recommend its next slice, with the map's estimate. When the owner has to pick the feature,
  name two or three, each with what a user gets from it, and say which you would take and why.
- **Cooldown mode:** the root to fix is picked after the pass, since new roots can change the
  ranking. One scored `(0, dev N)` is fixed when the owner picks it, so ask.

In ship mode, still report a pass that is due and the top roots under "Where things stand", so
the owner can call a cooldown. Don't offer them as what to do next.

A release is recommended only when CONTRIBUTING's "Releasing" rules hold, as the root check
printed, and there are commits to ship.

## 3. Answer

Under 200 words, in this shape:

- **Where things stand:** the mode, then one line each for PRs, features (any under way, and its
  next slice), findings (count by severity and reach, and what `five-whys-check.sh` printed),
  root causes (the first three in order, and any in progress), and the release (last tag, commits since, roots fixed since). Every number
  carries the command or file it came from.
- **What to do next:** two or three options in order, each with the rule that puts it there
  (quote CONTRIBUTING's words and section), the first marked as the recommendation. When
  recommending roots in cooldown mode, also note which 2–3 top open roots have disjoint `area:`
  labels (safe to run in parallel worktrees without colliding).

Then stop and let the owner choose; start nothing.
