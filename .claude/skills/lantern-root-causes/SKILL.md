---
name: lantern-root-causes
description: Lantern's five-whys pass over its open needs-5whys finding issues - each root cause filed as a type:root issue, each finding closed into its root, the roots ranked in the roadmap. Use in the Lantern repo when ten or more needs-5whys issues are open, before a release, or for "five whys" or /root-causes here. It runs the generic root-causes method with Lantern's inputs, labels and outputs.
---

# Root causes, for Lantern

CONTRIBUTING.md, "Findings and root causes", says when this runs and what it leaves behind. The
method is the user-level `root-causes` skill (`~/.claude/skills/root-causes`): five whys per
finding, an investigator per slice, one synthesis. Where it isn't installed: for each finding,
first confirm it still holds on `main`, then ask why from what someone sees, answering from
the code, `git log -S`, blame and PR discussions, until a cause that, fixed, prevents the whole
class; say how sure each answer is. This skill replaces the method's gathering of findings and
its "Report and persist".

## In

- The findings: every open `needs-5whys` issue, one finding each
  (`gh issue list --label needs-5whys --limit 200 --json number,title,body,labels`). Its body
  names the PR it came from, where it is and how to see it.
- The roots already known, so the findings they explain go to them:
  `gh issue list --label type:root --state all`.
- The severity, for ranking, from each finding's `sev:` label. `scripts/labels.sh` lists the
  levels worst first, with what each means; the worst scores as many points as there are
  levels, the least 1. A root's score is the sum over its findings.

## Out

Show the operator the ranked roots and the corrections first, and write to GitHub once they
say so.

- **A root already filed:** add the new findings to its checklist (`gh issue edit R
  --body-file <file>`), and comment with the links its chain gained.
- **A new root:** one issue each, with the root form's sections (the chain, the fix at the
  root, a first step, and the findings it explains as `- [ ] #N one line`):

      gh issue create --title "<the cause, in plain words>" --label type:root \
          --label cause:<one> --label area:<each> --body-file <file>

  One cause label, the closest of the `cause:` labels in `scripts/labels.sh`; the areas are
  its `area:` labels.
- **Each finding a root explains:** closed as a duplicate of the root, so GitHub links the two
  and nobody reads it as fixed:

      gh issue close N --duplicate-of R --comment "Rooted in #R: <its link in the chain>."
      gh issue edit N --add-label rooted --remove-label needs-5whys

- **A finding that doesn't hold on main:** `gh issue close N --reason "not planned" --comment
  "Doesn't hold on main at <sha>: <what was checked>."`, and `needs-5whys` removed.
- **A finding whose chain ran out of evidence:** left open with `needs-5whys`, and a comment
  saying what is missing.
- **The ranking:** the new roots go into `docs/ROADMAP.md`'s "Root causes" in a docs PR, and
  are labelled `scheduled` once it merges. The higher score ranks first. A tie goes to the root
  with the most severe finding, then to the one with more findings, then to the older issue.
  Roots with no scored finding (usually `cause:process`, found from how the work went) rank
  after every scored root, the one seen in more PRs first, then the older issue.
