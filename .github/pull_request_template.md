<!--
Title: one line a user would understand. The release notes are written from it.
CONTRIBUTING.md has the steps to merge.
-->

## Problem

<!-- What is wrong or missing, in a sentence or two. Link the issue. -->

## Change

<!-- How this fixes it. For a refactor, say "behaviour-identical". When this reshapes a type,
contract, or rule, list the readers (`rg` and its result), each old field (moved or dropped and
why), and each copy its findings named (deleted or kept and why). -->

Size: <!-- the estimate the owner agreed to, and GitHub's count, in the form CONTRIBUTING.md gives
("How a change gets merged", step 1) -->

## Decided

<!-- Each choice this PR made that someone could have made differently: what was chosen, what
was turned down and why, one line each, tagged (owner) with their words or a link, or (agent).
Include each must-fix's rule (its "Fix for" comment) and every answer from the owner. Write
"nothing beyond the Change" if there was none. It becomes part of the merged commit, so
git blame on a line reaches its reason without GitHub. -->

## Verification

<!-- What you ran and what you saw. "Tests pass" alone is not evidence. For unfinished runs
and what must be waited for, see CONTRIBUTING.md ("Open the PR"). Put the numbers or log lines
and the commit they ran on here, or in a comment this section links, not only a path on your
machine. Name the test behind each promised behaviour, or "not tested" and why. List each deleted
or renamed test in the form CONTRIBUTING.md gives (step 5). Say what you could not check. A UI
change shows the screen before and after. -->

## Reviews

<!-- Link each review comment, round by round, a line for each other lens that ran, and the
finding ledger. Unproven: what no review could check. Just before the merge, the last three lines
are filled in (CONTRIBUTING.md, "Merge"). -->

- Behaviour:
- Design:
- Check: <!-- each round's `R<n>-S`; none for a void round, or one with no finding -->
- Ledger:
- Unproven:
- Rounds: <!-- how many, and any that a push voided: "3 (R2 void)" -->
- Not reviewed: <!-- each commit after the last round, with why: "`abc1234`: merges main"; or "none" -->
- Findings: <!-- the issues filed, commented on or added to a root's checklist from the
  reviews, one per finding, or "none"; and the findings not filed (CONTRIBUTING.md,
  "Findings and root causes", step 1). -->
