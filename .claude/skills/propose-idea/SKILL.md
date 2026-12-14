---
name: propose-idea
description: Help someone with an idea for Lantern find out whether it is already planned, built, decided or turned down, then draft a feature issue for what is new. Use when a contributor says "I have an idea", "what if Lantern could...", "could we add...", or asks whether something is planned.
---

# Propose an idea

1. **Say the idea back** in one sentence: what an operator could do that they can't now, and
   when they would need it. Ask when that isn't clear.
2. **Look, in the order of AGENTS.md's "Where to look"**, with the idea's words and their
   synonyms (`ARCHITECTURE.md`'s glossary has Lantern's words, and the old names). Note what
   each place says, with a link:
   - Planned: `docs/ROADMAP.md`, and open `type:feature` issues.
   - Decided or turned down: closed issues, `wontfix` first, whose closing comment says why
     (`gh issue list --state closed --label wontfix --search "<words>"`); merged PRs and their
     discussion; ARCHITECTURE's non-goals and design decisions.
   - Already there: the GUIDE and the CHANGELOG, maybe under another name.
   - Behind a known cause: `type:root` issues.
3. **Answer plainly**: it is planned (where), already works (how), was decided (where, and
   why), was turned down (the reason), or is new. Quote the line that says so.
4. **Draft the issue** when it is new, or when the user brings something the reason for
   turning it down didn't weigh (then link that issue and say what's different). Use the
   feature form's sections (`.github/ISSUE_TEMPLATE/feature.yml`): what was checked, the
   problem (who has it, and when), the idea, and what you found, with links. Say which of
   ARCHITECTURE's goals and non-goals it touches.
5. **Show the draft**, and file it only when the user says so:
   `gh issue create --label type:feature --title "<the idea in one line>" --body-file <file>`.
