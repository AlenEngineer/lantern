---
name: ship
description: Take a finished Lantern branch to merged on main - order check, local checks, PR, CI, independent reviews (one per lens) posted on the PR, fixes, squash merge without asking. Use for /ship, "ship this", "open a PR and merge it", or when a change is ready to land. Lantern's copy; the global skill of this name reads it first, and it holds where the two differ.
---

# Ship, for Lantern

`CONTRIBUTING.md` is the one text of the rules (order check, local checks, review sorting,
findings, rounds, merge). Read it first. This file is complete on its own: it needs no other
copy of the skill. You are the PR's author, so you never review it yourself: other agents do.

## 1. Order

- Do the order check `CONTRIBUTING.md` names (a roadmap issue, a track to finish first). If
  the work waits on something unmerged, stop and say so.
- Check the diff against the size the owner agreed to: `CONTRIBUTING.md`'s Order step says when
  to stop and ask again, and what the PR's Size line holds, also when none was agreed.
- Check whether five whys is due: run `scripts/five-whys-check.sh`, which exits 1 and prints
  `due` or `overdue` with the signals that say so (2 means it couldn't tell: fix that first).
  `CONTRIBUTING.md` ("Findings and root causes", step 2) says whether a pass that is due can
  wait. If it can, say in one line that it is due, and go on. If it can't, stop and tell the
  operator so `/root-causes` runs first. Go on only when `CONTRIBUTING.md`'s
  "What comes next" puts this PR before the pass, or it is that pass's own roadmap PR, or the
  owner has waived the pass for it, quoted in Decided as step 2 says.
- Before opening a PR (or declaring a remediation wave done), check open `candidate-root`
  findings (`gh issue list --label candidate-root --state open -L 500`). If any worst-severity
  `candidate-root` findings remain open, list them in one line and ask the operator whether
  to fix now or defer to a follow-up PR instead of treating "0 open roots" as clear.

## 2. Check locally

- Run the local checks `CONTRIBUTING.md` names on what the diff touches. Follow the machine's
  build limits from your instructions (memory check before a heavy build, one build at a time),
  and run the app and its tests only as the `run-lantern` skill says.
- Commit with a short summary line, then what changed and why. Push the branch.

## 3. Open the PR and wait for CI

- Open it from `.github/pull_request_template.md` with each section filled in. The title is
  one line a user would understand, and the body is written for a human reviewer, not an agent:
  strip internal finding/root IDs (`F1`, `R1`), wave numbers, and internal struct names unless
  a reviewer needs them to grep, and speak in user and operator outcomes. A user-visible change
  updates the README in this PR. Link the PR in the issue the work is for, and for a
  feature's slice write the line `CONTRIBUTING.md` ("What comes next") asks for. If the host has
  PR tools (`pull_request_create`, `watch_pull_request`), use them instead of `gh`.
- Before the reviews, wait for the CI jobs `CONTRIBUTING.md`'s Rounds names; before the merge,
  for every required check. Use the host's PR watch, or wait for
  `gh run list --branch <branch>` to show the pushed SHA and run `gh run watch <id> --exit-status`.
  A failure: read its log, fix, push, wait again.

## 4. Reviews, one per lens, in parallel

Start them only once the description's Verification holds results, not promises, as
`CONTRIBUTING.md` says.

Spawn every lens `CONTRIBUTING.md` (step 6) runs on this diff in one batch, each a new agent,
on the model your own instructions name for reviews if they name one, and wait for all of
them. Pass every reviewer:
- The repo's **invariants / non-negotiables** (from `AGENTS.md` and `ARCHITECTURE.md`).
- The list of **open roots and candidates** (`gh issue list --label type:root --state open -L 500`
  and `gh issue list --label candidate-root --state open -L 500`) so reviewers skip findings
  already tracked by an open root (just naming the root's issue) and never trigger an infinite
  review loop.
- The **round**, the **commit** it reviews, and its lens's letter for its findings' IDs
  ([the ledger](#the-ledger)). Its report starts with the fixed heading
  ([below](#the-report-heading)), gives each finding its ID, and ends
  with an **Unproven** list: what it couldn't prove, and why.
- What each finding holds: what is wrong and the proof, its `area:`, whether it is about the PR,
  who is hurt, and the steps that reach it in use (`scripts/labels.sh`, above its `reach:`
  lines), or that the reviewer could write none. No severity, no reach, and nothing on what
  blocks: [the check](#the-check) decides those.
- The must-fix rule, pasted from `CONTRIBUTING.md`: from round 2 a reviewer raises only what it
  believes that rule would block.

- **Behaviour** (`general-purpose`). Its brief: the PR number and its claim (the PR's
  Problem and Change); how to get the PR's build and the base's, as `CONTRIBUTING.md` says
  (CI artifacts first, so nothing builds on this machine); the task: compare base and PR on
  the same inputs (output, errors, exit codes, files written, and time: when the diff touches
  a read path or a command a person waits on, time base and head on the repo's bench, or the
  same command several runs each), then attack the new behaviour
  with hostile input (bad encodings, huge or empty input, files changed meanwhile, slow or
  out-of-order events; for any async queue, counter, or loop in the diff, check what a joined
  or replaced request gets when the running one fails). For a refactor, any difference is a
  finding. When proving structured output is unchanged, compare parsed JSON (`jq -S`), not
  raw bytes, unless a consumer depends on byte order; never keep a format only to pass a byte
  diff. A slowdown is reported with its numbers from a release build, which the must-fix rule
  asks for. Its rules: build nothing it can download, scratch files under `~/.cache/` and
  deleted after, read the PR's description and every comment on it, read the decision record
  (the repo's `AGENTS.md`, "Where to look") for what the diff touches and follow CONTRIBUTING's
  rule for findings against a decision, and write each finding as above, with the command that
  shows it.
  Paste the review rules from the repo's `CONTRIBUTING.md` into the brief, since the reviewer
  can't read this file, and say which round this is. For a UI change, it looks at the changed
  screen before and after, and attaches both screenshots, or gives their paths.
- **Design** (`design-reviewer`). The brief is the PR number; the agent file has the rest.
- **Tests** (only when the diff matches, as `CONTRIBUTING.md`'s step 6 says; `general-purpose`,
  or a `test-reviewer` agent if you have one: the repo doesn't carry it). Same parallel batch; its
  brief is the PR number, the open roots list and these questions: does each test assert
  something a user or caller would notice, can it fail, does another test already prove it,
  would a row in an existing table do instead, is what Verification says of each deleted test
  true (`CONTRIBUTING.md`'s step 5), what is the net change in test lines, and what is
  the ratio of the PR's added test lines to its added production lines, against the limit in
  `CONTRIBUTING.md`'s step 5?

- **Resilience, contract, and any lens in `.claude/lenses/`** (only when the diff matches, as
  `CONTRIBUTING.md`'s step 6 says; `general-purpose`). Same parallel batch; its brief is the PR
  number, the open roots list, the review rules pasted from `CONTRIBUTING.md`, and the lens's
  question. A lens in `.claude/lenses/` has its own; the other two are:
  - Resilience: when a step the diff touches fails, stalls, repeats or is cut off midway, what
    is lost, left half-written, or left to grow or wait without a bound?
  - Contract: does the diff do what its linked issue asked, and does every reader and writer of
    each format, interface or config it changes, files already saved included, still agree?

Save each report to a file as it comes in, post it as a PR comment of its own, and link each in
the Reviews section, with the finding ledger.

### The check

Once every report of the round is in, and before anything is fixed or filed, start one new agent
that runs the `sort-findings` skill (`.claude/skills/sort-findings/SKILL.md`, by that path), on
the model your own instructions name for reviews. Its brief: the PR number, the round, the
commit, the round's reports as files, and the open roots. Post its report as the round's
`R<n>-S`, open the round's rows in [the ledger](#the-ledger) from it, and use its labels and what
it says blocks as they are. `CONTRIBUTING.md`'s Rounds has the rest: when a round needs no check,
when a finding seen outside a review needs none, and which round such a finding belongs to.
A finding that comes after its round's check, such as that one (`R<n>-X1`), gets another
`R<n>-S` from a new agent, with a row for it alone.

### The report heading

A report's first line:

    R<n>-<CODE> at <sha>: none | <k> findings      a lens's report
    R<n>-S at <sha>: pass | file | must-fix        the check's report, the round's verdict

`R2-B at 5327bb4: 2 findings` is round 2's behaviour review of that commit. The code is the
lens's letter (below), and the count is of the findings that stand, an earlier round's included.
A finding's own line starts `- **R2-B1** |`, and an earlier one that no longer stands
``- **R1-B1** | `dealt with` |``. An earlier finding stands when its failure still shows, or
the showing that it was wrong doesn't hold, unless the last check to read it said that it doesn't
block. Its failure also still shows when a path that reaches the rule of its `Fix for` isn't on
that list, or a listed path has no test. It then keeps its ID, and no new finding is raised for
it. One that no check has read, such as a void round's, stands while its failure shows. One that
was filed, or settled by the owner's answer, is `dealt with`. Each one that blocked gets its line:
`scripts/merge-gate.sh` waits for it.

The check's verdict is the worst in it: `must-fix` when a finding blocks, `file` when one is only
to file, `pass` for neither. Its rows are a table, one per finding that stands, with `yes` or `no`
under Blocks:

| ID | Same as | Severity | Reach | Blocks | Steps, or why none |
|---|---|---|---|---|---|
| R2-B1 | | sev:operator | reach:normal | yes | what a person does, control by control |

The `sort-findings` skill says what goes in each cell.

When `CONTRIBUTING.md`'s Rounds allows a re-check on the same commit, the lens that re-checks the
finding posts a second report for the same round and commit, and its `dealt with` ends the
must-fix.

### The ledger

One PR comment headed `Finding ledger`, with a row for every finding of every round, edited as
they end:

| ID | Finding | State |
|---|---|---|
| R1-D1 | one line, with its file and line | open |

An ID is the round, the lens's letter and a number: `R1-B1` behaviour, `R1-D1` design, `R1-T1`
tests, `R1-R1` resilience, `R1-C1` contract; a lens in `.claude/lenses/` takes a letter not used
here, nor `S` (the check) or `X` (seen outside a review). It never changes, and a later round
cites it. A finding starts `open` and ends in one of the states `CONTRIBUTING.md`'s merge step
lists.

### Handling findings

The check says which findings block. `CONTRIBUTING.md` owns what counts as about the PR,
must-fix, every other finding, and later rounds. Follow its text. Mechanics for must-fixes and
rounds:

- **A must-fix's fix starts with a written list.** Before any code, post a PR comment headed
  `Fix for <finding>`: **Rule:** what must hold, in one sentence. **Paths:** every place that
  reaches it, with file:line (all writers of the state, all callers of the decision, found
  with `rg`, not only the case the review showed), and an answer for every path the finding
  itself named: fixed, or not affected and why. **Decisions:** any recorded decision the
  fix touches (an owner's is never reversed by a fix). **Tests:** the test per path, failing first.
  **Docs:** for each new sentence the fix writes in a doc, a comment or the description, the
  code line (file:line) that makes it true.
  **Scope:** regressions your fix introduces are in scope. The fixer's brief is that comment.
- **The next round checks the list.** Each lens re-checks its own earlier findings, and
  behaviour the `X` ones too (`CONTRIBUTING.md`, Rounds): its brief lists their IDs and quotes
  the `Fix for` comment of each. "The report heading" says when such a finding still stands.
- **A second must-fix on the same operation** is not patched: it gets the premise check and the
  reshape of `CONTRIBUTING.md`'s must-fix rule, which also says when a further one goes to the
  owner and when to keep moving. Before posting a `Fix for`, list the PR's earlier ones
  (`gh pr view N --comments`, headed `Fix for`); if one names the same operation, this comment
  is the reshape's spec: the premise check's answer, the one function, and its callers moved to
  it.
- **A leftover that an open `type:root` issue explains** is recorded as `CONTRIBUTING.md`
  ("Findings and root causes", step 1) says, with `gh issue edit R --body-file <file>`.
- **Re-running reviews.** When a round has a must-fix, once all are dealt with, follow
  `CONTRIBUTING.md`'s Rounds rule: push, wait for the CI jobs it names, and run all reviews
  again on the current head, each as a new agent; or only the lens that raised it, when Rounds
  says so.
- **Multi-lane / cross-file seam check:** when two or more parallel lanes merge into one branch
  or stack, run one boundary-free seam audit (a new agent) over the combined `base..HEAD` diff
  before landing, checking each new rule against files outside the lane that wrote it
  (`README.md`, `docs/`, scripts, and cross-module seams).

## 5. Merge

Follow `CONTRIBUTING.md`'s merge step: re-check every finding issue filed, commented on or
added to a root's checklist in earlier rounds against the final head (closing any that later
commits fixed with `--reason "not planned"`, removing the status label it held, with the commit
and what was checked, and updating moved line references), check Verification and Decided, and
fill in the Reviews footer.

If the PR closes a `type:root` issue, first read that root with its comments (`gh issue view R
--json body,comments`) and check it against `CONTRIBUTING.md` ("Findings and root causes",
step 4), which says what must be done or moved before a root closes. If anything is left, take
the closing keyword out of the PR's description.

Then run `scripts/merge-gate.sh PR`, whose header says what it checks and what stays yours. Fix
what it names, never the wording alone to get past it, and run it again until it exits 0.

When `CONTRIBUTING.md`'s merge step is met and the gate passes, merge with a squash and delete the branch, with the
PR's description as the commit body unchanged:
`gh pr view PR --json body -q .body > <file>`, then
`gh pr merge PR --squash --delete-branch --body-file <file>` (the owner's choice on 2026-12-20:
`gh`, not a merge tool that rewraps the body). Afterwards on
`main`, diff `git log -1 --format=%B` against `<file>` (stripping the subject line) and report
any mismatch rather than eyeballing it. Don't ask first, unless the owner said to hold this PR
or only to open it.

Then switch to `main`, pull, comment on the issue the work was for with what merged and what
is left, and remove any worktree the work used. For each `type:root` checklist box this PR fixed,
check that its fix is on `main` and tick that box (`gh issue edit R --body-file <file>`): after
the merge, one by one, never all of a root's boxes with one replacement. If this PR filed findings and
`scripts/five-whys-check.sh` now reports `due` or `overdue`, tell the operator, and whether
the pass can wait (the same step 2).
