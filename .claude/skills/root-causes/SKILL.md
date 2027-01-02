---
name: root-causes
description: Lantern's five-whys pass over its open needs-5whys finding issues - each root cause filed as a type:root issue, each finding closed into its root, the roots ranked in the roadmap - or, with --scope roots, a read-only audit of the open and closed roots themselves. Use in the Lantern repo in a cooldown, before a release, when a pass that is due can't wait (CONTRIBUTING.md says when), or for "five whys", /root-causes or /root-causes --scope roots here. Lantern's copy; the global skill of this name reads it first, and it holds where the two differ; it runs the global method with Lantern's inputs, labels and outputs.
---

# Root causes, for Lantern

CONTRIBUTING.md, "Findings and root causes", says when this runs (step 2)
and what it leaves behind.
Where this and the global `root-causes` skill differ, this one holds. For the method itself (five
whys per finding, an investigator per slice, one synthesis), use the global skill's steps 2-4
(`~/.claude/skills/root-causes/SKILL.md`), not its own pointer back here. Where it isn't
installed: for each finding,
first confirm it still holds on `main`, then ask why from what someone sees, answering from
the code, `git log -S`, blame and PR discussions, until a cause that, fixed, prevents the whole
class; say how sure each answer is. This skill replaces the method's gathering of findings and
its "Report and persist".

**`--scope roots`** (audit or cluster the roots, not the findings): follow the global skill's
"Scope: `roots`" section instead of the rest of this file. CONTRIBUTING.md, "Findings and root
causes", step 3, says when it runs and how roots are scored, and `scripts/five-whys-check.sh
--rank` computes the scores. Where the global skill isn't installed: check each open and closed
root's boxes against `main`, and report stale roots, wrong ticks, closed+open subsystem churn,
and shared concrete fixes. What the audit changes on GitHub waits for the operator's yes, as
below.

## In

- The findings: every open `needs-5whys` and `candidate-root` issue, one finding each
  (`gh issue list --label needs-5whys --limit 500 --json number,title,body,labels` and the same
  for `candidate-root`). Its body names the PR it came from, where it is and how to see it.
- The roots already known, so the findings they explain go to them:
  `gh issue list --label type:root --state all --limit 500 --json number,title,body,labels,state`
  (write full bodies locally, never truncated, so slices see every existing checklist line).
- The severity and the reach, for ranking, from each finding's `sev:` and `reach:` labels
  (`scripts/labels.sh` says what each means), scored as CONTRIBUTING.md, "Findings and root
  causes", step 3 says.

## Triage, first

You own it (CONTRIBUTING.md, "Findings and root causes", step 2), before any five whys:

- Each `needs-5whys` issue holds one finding. A bundle is split with the `file-finding` skill
  and closed as not planned, with a comment linking the issues it became.
- Each has the right `sev:` and `reach:` labels: hand the issues to one new agent that runs the
  `sort-findings` skill (`.claude/skills/sort-findings/SKILL.md`, by that path), and take its
  labels. One it calls a duplicate goes to the issue it
  repeats, as a comment there, and is closed.
- Each has the `area:` label its body supports, by `scripts/labels.sh`.
- Each open `type:root` issue has one `cause:` label and its `area:` labels.

Show the operator the changes, each with a one-line reason, and write once they say so:

    gh issue edit N --add-label <right> --remove-label <wrong>

A `reach:contrived` finding goes no further, closed as CONTRIBUTING's step 1 says:

    gh issue edit N --add-label reach:contrived --remove-label needs-5whys
    gh issue close N --reason "not planned" --comment "Not reachable in use: <why>."

The five whys then run over the findings that are left.

## Out

Show the operator the ranked roots and the corrections first, and write to GitHub once they
say so.

- **An open root already filed:** add the new findings to its checklist (`gh issue edit R
  --body-file <file>`), and comment with the links its chain gained.
- **A closed root that names the cause:** no new root. Tick its stale boxes, then reopen it or
  park the findings, as CONTRIBUTING.md ("Findings and root causes", step 2) says; a parked
  finding's comment names the closed root. A reopened one is ranked again:

      gh issue reopen R && gh issue edit R --remove-label scheduled

- **A new root:** filed when it meets the bar in CONTRIBUTING.md ("Findings and root causes",
  step 2), or for a `cause:process` root found from how the work went. One issue each, with the
  root form's sections (the chain, the fix at the root, a first step, and the findings it
  explains as `- [ ] #N one line`, or, for one with no issue of its own,
  `- [ ] one line (sev:<one>, reach:<one>)`, the labels a check gave it):

      gh issue create --title "<the cause, in plain words>" --label type:root \
          --label cause:<one> --label area:<each> --body-file <file>

  One cause label, the closest of the `cause:` labels in `scripts/labels.sh`; the areas are
  its `area:` labels.
- **A finding whose cause is below the bar:** parked as CONTRIBUTING.md step 2 says, so it no
  longer counts toward `scripts/five-whys-check.sh`'s due signals:

      gh issue edit N --add-label candidate-root --remove-label needs-5whys
      gh issue comment N --body "Candidate root (<short cause>): parked until it repeats."

- **Each finding a root explains:** closed as a duplicate of the root, so GitHub links the two
  and nobody reads it as fixed:

      gh issue close N --duplicate-of R --comment "Rooted in #R: <its link in the chain>."
      gh issue edit N --add-label rooted --remove-label needs-5whys --remove-label candidate-root

  GitHub can tick the finding's box on R on that close. Read R's body again after it
  (`gh issue view R --json body -q .body`), and untick any box it ticked whose fix isn't on
  `main` (`gh issue edit R --body-file <file>`): a ticked box drops out of the root's score.

- **A finding that doesn't hold on main:** `gh issue close N --reason "not planned" --comment
  "Doesn't hold on main at <sha>: <what was checked>."`, and the status label it held
  (`needs-5whys` or `candidate-root`) removed.
- **A finding whose chain ran out of evidence:** parked as `candidate-root` (removing
  `needs-5whys` so it does not keep `five-whys-check.sh` permanently due), with a comment
  saying what evidence is missing; later passes re-read it.
- **The ranking:** the new and reopened roots go into `docs/ROADMAP.md`'s "Root causes", ranked as
  CONTRIBUTING.md, "Findings and root causes", step 3 says, in a docs PR, and are labelled
  `scheduled` once it merges. `scripts/five-whys-check.sh --rank` prints the list; its header
  says what it can't rank.
- **In a cooldown:** a comment on the open `Cooldown` issue that the pass is done (CONTRIBUTING.md,
  "What comes next").
