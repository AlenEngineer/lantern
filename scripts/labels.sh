#!/usr/bin/env bash
# Creates or updates the repository's labels from the one list below, which
# CONTRIBUTING.md ("Issues and labels", "Findings and root causes") says how
# to use. It is the one place a label's meaning is written: the docs and the
# skills point here. Safe to run again: a label that exists takes the list's
# colour and description. `bug` and `enhancement` are renamed to type:bug and
# type:feature, so their issues keep them. A label the list doesn't name is
# left alone: retire one by hand.
#
#   scripts/labels.sh
#
# Needs gh, logged in as someone who can edit the repository's labels.
set -euo pipefail
cd "$(dirname "$0")/.."

existing=$(gh label list --limit 1000 --json name --jq '.[].name')
has() { grep -qxF -- "$1" <<<"$existing"; }

# Each line: name|colour|description|the old name it is renamed from.
while IFS='|' read -r name color description old; do
    [[ -z $name || $name == '#'* ]] && continue
    if [[ -n $old ]] && has "$old" && ! has "$name"; then
        gh label edit "$old" --name "$name" --color "$color" --description "$description"
        echo "renamed $old to $name"
        continue
    fi
    if [[ -n $old ]] && has "$old"; then
        echo "both $old and $name exist: move $old's issues to $name by hand" >&2
    fi
    gh label create "$name" --color "$color" --description "$description" --force
done <<'LABELS'
# The type: one per issue.
type:bug|d73a4a|Doesn't do what the guide or the code says|bug
type:feature|a2eeef|Something new Lantern should do|enhancement
type:finding|fbca04|Noticed by a review or an agent, not a must-fix: one finding per issue
type:root|5319e7|A root cause from a five-whys pass, with the findings it explains

# Where a finding or a root cause stands.
needs-5whys|e99695|A finding waiting for the next five-whys pass
rooted|c5def5|A finding a type:root issue explains, closed as a duplicate of it
scheduled|0e8a16|A root cause ranked in docs/ROADMAP.md

# The area: findings and root causes. One line each, as area:<name>|bfd4f2|<what it covers>.
# The issue forms' dropdowns copy the names, since GitHub can't read this file;
# scripts/check-labels.sh checks them.
area:keys|bfd4f2|Keys, focus and what a press does
area:search|bfd4f2|The search box, bangs and results
area:plan|bfd4f2|Plans: steps, sections, loops and the plan's file
area:show|bfd4f2|Show mode: the spine, the next press, detours and the way back
area:stage|bfd4f2|The stage window and what the room sees
area:media|bfd4f2|Video, sound, pictures, PDFs, decks and YouTube's player
area:recovery|bfd4f2|A show's log, and picking a service up after a crash
area:remote|bfd4f2|The phone remote
area:sources|bfd4f2|Sources: folders, Bibles, links, clocks, text, YouTube and image search
area:harness|bfd4f2|scripts/e2e.sh, its scripts and the tests' helpers
area:docs|bfd4f2|The docs, the skills and the agents
area:release|bfd4f2|Releasing, CI and the changelog

# The severity: findings. Worst first, which is how they score (CONTRIBUTING.md,
# "Findings and root causes", step 3). The finding form's dropdown copies
# these lines, checked by scripts/check-labels.sh.
sev:room|b60205|Can change what the room sees, or lose or misdirect a go or back press
sev:operator|d93f0b|Misleads the operator, blocks an action, or changes the plan unasked
sev:dev|fef2c0|Developer-facing: code shape, docs, tests, the harness

# The kind of cause: root causes, one each. The root form's dropdown copies the
# names, checked by scripts/check-labels.sh.
cause:no-owner|d4c5f9|No single owner for a state or a decision
cause:rule-duplicated|d4c5f9|One rule written in several places
cause:unstated-assumption|d4c5f9|An assumption never written down
cause:unbounded-dependency|d4c5f9|A dependency whose time or cost has no bound
cause:harness-blind|d4c5f9|The checks can't see it
cause:process|d4c5f9|How the work is done, not the code

# Kept from before; wontfix now says how it is used.
wontfix|ffffff|Decided against: closed with a one-line reason
no-changelog|cfd3d7|No changelog entry needed: nobody would notice this change (a refactor, tests)
documentation|0075ca|Improvements or additions to documentation
accessibility|f143ab|Barrier affecting people with disabilities
duplicate|cfd3d7|This issue or pull request already exists
good first issue|7057ff|Good for newcomers
help wanted|008672|Extra attention is needed
invalid|e4e669|This doesn't seem right
question|d876e3|Further information is requested
LABELS
