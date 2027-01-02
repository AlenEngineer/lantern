---
name: file-finding
description: File a Lantern finding not fixed on its PR - from a review, an agent's run, or anything noticed in passing - as its own issue, as a comment on the open issue it duplicates, or, once a check has labelled it, as a checklist item on an open root that explains it. Use after a review round lists findings not fixed on the PR, or whenever you see a problem you won't fix in the change at hand. Lantern's copy; the global skill of this name reads it first, and it holds where the two differ.
---

# File a finding

One finding, one issue. `CONTRIBUTING.md` ("Findings and root causes") has the rules, and
`scripts/labels.sh` the labels: read both first. A must-fix is dealt with on its PR, and filed
only where CONTRIBUTING's step 6 allows it (the owner answered "later", or its exception for a
regression first found after round 3). For each finding:

1. **Say it in one line**, as someone sees it: what is wrong, and where. Then its scenario:
   who is hurt, and the steps that reach it in use. Its `sev:` and `reach:` labels are the ones
   a check gave it (the round's `R<n>-S`, or another report of the `sort-findings` skill): take
   them as they are. A finding no check has read gets your best answer by `scripts/labels.sh`,
   which the next five-whys triage checks. A `reach:contrived` finding stops here: CONTRIBUTING's
   step 1 says where it goes instead.
2. **Search the open issues**, with two or three of its most distinctive words, then by area:

       gh issue list --search "<words>"
       gh issue list --label area:<area>

   Read the likely ones. A finding already filed gets a comment on that issue with what is
   new (the PR it came from, where it was seen this time, how to see it), not a second issue.
   When the match is an open `type:root` and a check has read the finding, it goes on that
   root's checklist, never only in a comment (CONTRIBUTING's step 1), with the check's labels, as
   `- [ ] one line, at <file>:<line> (from #<PR>) (sev:<one>, reach:<one>)`:
   `gh issue edit R --body-file <file>`, with the root's whole body in the file. A finding
   no check has read is filed as its own issue (step 3 here) even then, and its body names the
   root.
   A closed issue that matches is linked from the new one: "seen again after #N".
3. **Otherwise file it**, with the finding form's sections
   (`.github/ISSUE_TEMPLATE/finding.yml`), so a five-whys pass can read it.
   `scripts/file-finding.sh` reads the title from a file, so no shell expands it, adds
   `type:finding` and `needs-5whys`, and refuses a label `scripts/labels.sh` doesn't have:

       scripts/file-finding.sh <title file> <body file> area:<one> sev:<one> reach:<one>

   with this body:

       ### Where it came from
       #<PR>, <behaviour or design> review, round <n> (a link to the comment), or the run.
       ### Where it is
       <file>:<line> on main at <short sha>, or the screen and what was on it.
       ### What happens, and what should
       ...
       ### How to see it
       A command, the steps, or a test.
       ### Scenario
       Who is hurt, and what they are doing in use when it happens.

   The severity and reach are step 1's; the area, the closest `area:` label in
   `scripts/labels.sh`, by what it covers and its paths. A label in `scripts/labels.sh` that gh
   can't find means `scripts/labels.sh` hasn't been run: say so, don't make the label up.
4. **List the issues** filed, commented on or added to in the PR's Findings line.

Never bundle findings in one issue, handle non-must-fixes on the PR only as CONTRIBUTING's
step 6 ("Every other finding") allows, and never file one without its place (a file and line,
or a screen): without one it is an opinion.
