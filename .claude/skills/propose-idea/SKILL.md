---
name: propose-idea
description: Help someone with an idea for Lantern find out whether it is already planned, built, decided or turned down, then draft a feature issue for what is new. Use when a contributor says "I have an idea", "what if Lantern could...", "could we add...", or asks whether something is planned. Lantern's copy; the global skill of this name reads it first, and it holds where the two differ.
---

# Propose an idea

`AGENTS.md` ("Where to look") lists where each answer is, in order, and `CONTRIBUTING.md` how
an idea turned down is closed. Read both first.

1. **Say the idea back** in one sentence: what a user could do that they can't now, and when
   they would need it. Ask when that isn't clear.
2. **Look, in the order of "Where to look"**, with the idea's words and their synonyms (the
   design document's glossary, if it has one, has the project's words and the old names).
   Note what each place says, with a link:
   - Planned: the roadmap, and open `type:feature` issues.
   - Decided or turned down: closed issues, `wontfix` first, whose closing comment says why
     (`gh issue list --state closed --label wontfix --search "<words>"`); merged PRs and their
     discussion; the design document's non-goals and decisions.
   - Already there: the user docs and the changelog, maybe under another name.
   - Behind a known cause: `type:root` issues.
3. **Answer plainly**: it is planned (where), already works (how), was decided (where, and
   why), was turned down (the reason), or is new. Quote the line that says so.
4. **Draft the issue** when it is new, or when the user brings something the reason for
   turning it down didn't weigh (then link that issue and say what's different). Use the
   feature form's sections (`.github/ISSUE_TEMPLATE/feature.yml`): what was checked, the
   problem (who has it, and when), the idea, and what you found, with links. Say which of the
   design document's goals and non-goals it touches.
5. **Show the draft**, and file it only when the user says so:
   `gh issue create --label type:feature --title "<the idea in one line>" --body-file <file>`.
