---
name: map-feature
description: Map what it takes to ship one planned Lantern feature - what was already decided about it, the code it touches, which open root causes really block it, and its slices in order with a size for each - without being drawn into root causes it doesn't need. Use for /map-feature, "map this feature", "what does #N need", "what blocks this feature", or before the first slice of a type:feature issue or a roadmap item. Reads only.
---

# Map a feature, for Lantern

One feature in, one ordered list of slices out. `CONTRIBUTING.md` ("What comes next") says when
a feature needs a map and what a root cause has to do to go ahead of it. Read that section,
step 1 of "How a change gets merged", and `AGENTS.md` ("Where to look") first.

This skill only reads. It changes nothing on GitHub or in the repo.

**In:** a `type:feature` issue, or an item in one of `docs/ROADMAP.md`'s feature sections. With
neither, the idea isn't planned yet: use the `propose-idea` skill.

## 1. Say what ships

Run `git fetch -q` and read the code at `origin/main`. Read the issue with its comments, or the
roadmap item. Say in one sentence what a user can do once it ships that they can't now. When
the text allows two readings that lead to different slices, ask the owner which.

## 2. Check what was decided

Look in the order of "Where to look", with the feature's words and their old names from the
glossary. Keep each decision that limits how the feature can be built, with its link and who
made it. If the owner turned the feature, or a part of it, down, stop: quote the decision and
ask whether it is reopened.

## 3. Find the code it touches

Follow the feature from what the user presses to what changes on the stage, in the saved plan
and in the show's log, and list each file it must change. Then name the areas:

    printf '%s\n' <each file> | scripts/areas.sh

A file that doesn't exist yet is in no area, so take its area from what `scripts/labels.sh`
says each one covers.

## 4. Sort the open root causes

List the open roots in those areas, with their bodies:

    gh issue list --label type:root --state open -L 500 --json number,title,labels,body \
        --jq '.[] | select(any(.labels[].name; IN("area:<one>", "area:<two>")))'

Put each in one of three groups, by reading its chain and the code it names, never by its title
or its place in the roadmap:

- **Blocks.** The feature can't be built cleanly until this is fixed. Name the function, type or
  contract field the feature has to go through (`file:line`), and what goes wrong if it is
  built on that as it is. If you can't name one, the root doesn't block.
- **Friction.** The feature can be built without it, at a cost. Say the cost in one line, for
  both ways: building now (a case left wrong, code written twice) and fixing it first (its
  size). The owner chooses. Until they do, it isn't in the slices.
- **Unrelated.** Everything else, however high it ranks. Sharing an area or a file isn't enough.

If step 3 led to code that a root in another area explains, sort that root too. If an open PR
already fixes a root that blocks, say so, and the feature waits for that PR.

## 5. Cut the slices

In the order they merge:

1. For each root that blocks, the smallest part of its fix that the feature needs. The rest of
   the root stays open.
2. The feature, in slices that each merge on their own and leave `main` working. The first is
   the smallest one a user would notice.

Give each slice the estimate that step 1 of "How a change gets merged" asks for. Base the lines
on the code you read and on a merged PR of the same kind (`gh pr list --state merged --search
"<words>" --json number,title,additions,deletions`), and name that PR. With none to compare,
say that the number is a guess.

## 6. Answer

Under 400 words, in this shape:

    ## Feature map: <the feature> (#N or the roadmap item), on <short sha of origin/main>

    **Ships:** <the sentence from step 1>
    **Decided already:** <each decision that limits it, with its link; or none found>
    **Areas:** <the labels>
    **Blocks:** #N <file:line, and what goes wrong>; or none
    **Friction:** #N <the cost of each way>, for the owner to choose; or none
    **Unrelated:** <how many were read and skipped, by number>

    1. <slice> (<root part or feature>): about <n>-<m> lines; <new commands or fields>; <what a
       user sees>; smallest: <the smallest slice beside it>
    2. ...

    **Not checked:** <what the map rests on that wasn't read or run>

Then stop: the owner agrees to the first slice's size before anyone starts it. Offer to keep the
map as a comment on the feature's issue, its heading unchanged, since `whats-next` finds it by
that heading. A roadmap item with no issue needs one first (the `propose-idea` skill). Post only
when the owner says so.
