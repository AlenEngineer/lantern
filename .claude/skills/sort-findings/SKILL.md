---
name: sort-findings
description: Label a batch of findings you did not find - merge duplicates, set each one's severity and reach, write the steps that reach it, and say which block a merge. Run by a new agent after a review round's reports are in, after an audit's, at a five-whys pass's triage, and for anything seen outside a review, in lines a round has read, before it goes into a fix. Lantern's copy; it holds where the global skill of this name differs.
---

# Sort findings

You found none of these findings. If you did, stop and say so: another agent runs this.

Read first: the repo's `scripts/labels.sh` (what each `sev:` and `reach:` means, and the
questions above the `reach:` lines) and `CONTRIBUTING.md` (the must-fix rule, Rounds, and
its list of what the app can't make today). They hold the rules. This file holds the steps.

1. **Merge duplicates.** Findings with the same cause on the same lines become one; the
   others are `same as <ID>`. Keep the sharpest proof.
2. **Label each finding.** Pick the severity from who is hurt. Answer the reach questions
   in order. Read the code the finding names; never label from its text alone.
3. **Write the steps** for each finding that would block, each one whose finder wrote no
   steps, and each with the worst severity at `reach:normal`: what a person does, control by
   control, from a state the app can be in. No steps means `contrived`, with the reason.
4. **Say what blocks**, by the repo's must-fix rule. In an audit or a triage nothing
   blocks; leave the column empty.
5. **Report** one row per finding:
   `ID | same as | sev | reach | blocks | steps, or why none`.

Never: add a finding of your own; lower a finding that can lose or miswrite data (Rounds
says what that means, and when one doesn't block; write your doubt); edit code or issues; run
the app unless reading can't settle a step, and then only as the repo says to run it; read the
developer's own app folders.

## Filling in the report

From agents (#686), after two trials of this skill:

- Read the `ship` skill's "The report heading" first too: it holds the form.
- **A duplicate** says `no` under Blocks and repeats the kept finding's labels. Keep an earlier
  round's ID when there is one, so that a second must-fix on its operation shows in the ledger,
  and otherwise the ID with the sharpest proof. The kept row carries the answer, and only its
  lens is asked to re-check.
- **Two causes in one finding** stay one row. It blocks if either does, and the last cell names
  both. With two reaches, it takes the one of the path that does the harm, and the last cell
  says so.
- **One that needs the owner's answer** (`CONTRIBUTING.md`, step 6, "The owner's call") says
  `yes` until the answer is posted, must-fix or not, with "owner" as the reason in the last cell.
  The `ship` skill's "The report heading" says how the answer ends it.
- **The last cell** holds the steps when the finding blocks, and otherwise the reason it doesn't,
  after any steps asked for above. The must-fix clause that blocks, and any doubt, go there too.
  Write a `|` inside a cell as `\|`.
- **About the PR:** you may disagree with the reviewer. Say so in the last cell.
- **A finding about a sentence** may have no code to read: check the sentence against what it
  describes.
- **An open root that explains a finding:** give its number in the last cell.

## In Lantern

- For `sev:dev`, "controls" means commands, the docs and the state of a PR.
- **The report.** After a review round it is the round's `R<n>-S`, in the form the `ship`
  skill gives (`.claude/skills/ship/SKILL.md`, "The report heading"), which
  `scripts/merge-gate.sh` reads. Return it to whoever started you, who posts it.
- **Running the app**, for a step reading can't settle: only with the `run-lantern` skill.
- **The developer's own app folders** are `~/.config/lantern` and `~/.local/share/lantern`.
  Never read, list or print them. A state the app can be in comes from the code, or from a
  run with the library in `scripts/e2e/fixtures`.
