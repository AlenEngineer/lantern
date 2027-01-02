---
name: whats-next
description: Show where Lantern's tracked work stands - open PRs, findings waiting for five whys, the ranked root causes, what the next release needs - read live from GitHub and git, then recommend what to do next by CONTRIBUTING's rules. Use for /whats-next, "what should we do", "what's next", "where are we", "catch me up on the repo", or at the start of a session with no task given. Lantern's copy; the global skill of this name reads it first, and it holds where the two differ.
---

# What's next, for Lantern

The state is read live, every time: never from a doc's "next" line, a memory note or an earlier
session's summary, which go stale. The rules come from `CONTRIBUTING.md` ("How a
change gets merged", "Findings and root causes", "Releasing") and `scripts/labels.sh`. Read
those sections first and apply what they say. The only thing this skill adds is the order in
§2 for weighing them against each other, which CONTRIBUTING doesn't set; where CONTRIBUTING
says otherwise, it holds. This file is complete on its own: it needs no other copy of the skill.

This skill only reads. It changes nothing on GitHub or in the repo.

## 1. Gather

Run these (add `-L 500` where a list can be long: `gh` stops at 30 by default, so never count
from a list without it):

- **Open PRs and where each stands:** `gh pr list -L 100 --json number,title,headRefName,body,isDraft,statusCheckRollup,updatedAt`,
  and `gh pr view N --comments` for each, to see whether CI is green, which review rounds have
  run, whether a must-fix is open (the `must-fix` entry in the header of `scripts/merge-gate.sh`
  says when one is), and whether its last comments ask the owner something.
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
  on its own) lets be worked directly, found with the labels it names; open `type:bug` issues;
  and `type:feature` issues the roadmap lists.
- **Waiting on the owner:** from the PR comments read above, and
  every comment on every open issue, any question to the owner with no answer after it. Never
  only the most recently updated issues: one bulk relabel pushes a question out of those.
  `gh issue list --search "comments:>0" -L 500 --json number,title,comments --jq '.[] | "#\(.number) \(.title)", (.comments[] | "  \(.createdAt) \(.author.login): \(.body)")'`

Fetch with `git fetch -q` first so `origin/main` is current.

## 2. Decide

Apply CONTRIBUTING's rules to what you gathered. Where more than one applies, this order (the
skill's own, see above) picks the recommendation; the rest still go in the list:

1. A PR is open (red, mid-review, a must-fix open, ready to merge): finish it first. A draft,
   or one the owner put on hold, waits as CONTRIBUTING says and is only listed.
2. A question waits on the owner: ask it.
3. Five whys is due by CONTRIBUTING ("Findings and root causes"): `scripts/five-whys-check.sh`
   printed `due` or `overdue`, or a release is wanted. It is run with the `root-causes` skill,
   triage included. Its new roots can change the ranking, so the root to fix next is picked
   after it.
4. A finding CONTRIBUTING lets be worked directly is open: fix it.
5. Otherwise: fix the first root cause in the roadmap that has no fix open (one scored
   `(0, dev N)` is fixed when the owner picks it, so ask) — unless an open cheap prerequisite
   root marks `Unblocks:` covering it, in which case recommend that unblocker first.

A release is recommended only when CONTRIBUTING's "Releasing" rules hold, as the root check
printed, and there are commits to ship.

## 3. Answer

Under 200 words, in this shape:

- **Where things stand:** one line each for PRs, findings (count by severity and reach, and
  what `five-whys-check.sh` printed), root causes (the first three in order, and any in
  progress), and the release (last tag, commits since, roots fixed since). Every number
  carries the command or file it came from.
- **What to do next:** two or three options in order, each with the rule that puts it there
  (quote CONTRIBUTING's words and section), the first marked as the recommendation. When
  recommending roots, also note which 2–3 top open roots have disjoint `area:` labels (safe to
  run in parallel worktrees without colliding).

Then stop and let the owner choose; start nothing.
