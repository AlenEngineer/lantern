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

# Each line: name|colour|description|the old name it is renamed from|paths.
# Only area: lines have paths (scripts/areas.sh reads them).
while IFS='|' read -r name color description old _paths; do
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
candidate-root|fbca04|A finding whose cause has not repeated enough for a root yet; re-checked next pass
rooted|c5def5|A finding a type:root issue explains, closed as a duplicate of it
scheduled|0e8a16|A root cause ranked in docs/ROADMAP.md

# The area: findings, root causes, PRs, and the scope of commits and branches
# (CONTRIBUTING.md, "Areas and scopes"). One line each, as
# area:<name>|bfd4f2|<what it covers>||<the paths it lives in>: the paths are
# patterns, space-separated, matched as bash's [[ == ]] does (* matches any
# characters, / too). An area is a concern, not always a directory, so two
# areas' paths can overlap. scripts/areas.sh names the areas a change's paths
# fall in. Every tracked file is in an area or on the unmapped list below.
# The issue forms' dropdowns copy the names, since GitHub can't read this file;
# scripts/check-labels.sh checks them, that each pattern matches a file, and
# that no file is left out unlisted.
area:keys|bfd4f2|Keys, focus and what a press does||crates/app/src/keys.rs crates/app/src/input.rs crates/app/src/press.rs crates/app/src/handlers/ops.rs crates/app/src/handlers/pointer.rs crates/app/src/handlers/gesture.rs crates/app/src/ui/typing.rs crates/ui/src/claim.rs
area:search|bfd4f2|The search box, bangs and results||crates/searcher/* crates/app/src/handlers/search.rs crates/app/src/library/search.rs crates/app/src/ui/typing.rs
area:plan|bfd4f2|Plans: steps, sections, loops and the plan's file||crates/orchestrator/src/plan/* crates/orchestrator/fixtures/plan_* crates/orchestrator/src/history.rs crates/orchestrator/src/fill.rs crates/orchestrator/src/note.rs crates/orchestrator/src/rehearse.rs crates/orchestrator/src/timing.rs crates/app/src/plan/* crates/app/src/run/* crates/app/src/popover.rs crates/app/src/handlers/plan_edit.rs crates/app/src/handlers/plan_files.rs crates/app/src/handlers/rail.rs crates/app/src/handlers/side_panel.rs crates/app/src/handlers/popover.rs crates/app/src/handlers/selection.rs crates/orchestrator/src/lib.rs crates/orchestrator/src/session.rs
area:show|bfd4f2|Show mode: the spine, the next press, detours and the way back||crates/orchestrator/src/show/* crates/engine/src/run.rs crates/engine/tests/show.rs crates/engine/tests/service_flow.rs crates/app/src/mode.rs crates/app/src/press.rs crates/app/src/dashboard/* crates/app/src/handlers/mode.rs crates/app/src/handlers/show_tests.rs crates/engine/src/lib.rs crates/orchestrator/src/session.rs crates/app/src/dashboard.rs crates/app/src/main.rs
area:stage|bfd4f2|The stage window and what the room sees||crates/showman/* crates/app/src/stage.rs crates/app/src/stage_view.rs crates/app/src/output/* crates/app/src/windows.rs crates/app/src/handlers/windows.rs crates/app/src/handlers/feed.rs crates/app/src/handlers/desktop_tests.rs crates/engine/tests/stage_follows_plan.rs crates/engine/tests/fades.rs crates/engine/tests/outputs.rs
area:media|bfd4f2|Video, sound, pictures, PDFs, decks and YouTube's player||crates/app/src/media/* crates/web/* crates/web-protocol/* crates/app/src/handlers/audition.rs crates/app/src/handlers/preload.rs crates/app/src/library/thumbs.rs crates/app/src/library/lengths.rs
area:recovery|bfd4f2|A show's log, and picking a service up after a crash||crates/orchestrator/src/show/file.rs crates/orchestrator/src/show/v1.* crates/orchestrator/src/show/tests.rs crates/engine/src/run.rs crates/engine/src/lib.rs crates/app/src/main.rs
area:remote|bfd4f2|The phone remote||crates/remote/* crates/app/src/phone.rs crates/app/src/handlers/remote_feed.rs
area:sources|bfd4f2|Sources: folders, Bibles, links, clocks, text, YouTube and image search||sources/* crates/resource/* crates/app/src/library/* crates/app/src/own.rs crates/app/src/config.rs crates/app/src/settings.rs crates/app/src/handlers/settings.rs crates/app/src/handlers/shelf.rs
area:harness|bfd4f2|scripts/e2e.sh, its scripts and the tests' helpers||scripts/e2e.sh scripts/e2e/* scripts/isolated.sh scripts/windows/shot.* crates/app/src/script.rs crates/app/src/handlers/script_driver.rs .claude/skills/run-lantern/*
area:ui|bfd4f2|The shared widgets, theme, fonts and renderer patch||crates/ui/* crates/app/src/ui/* crates/app/fonts/* vendor/*
area:docs|bfd4f2|The docs, the skills and the agents||README.md AGENTS.md CLAUDE.md CONTRIBUTING.md ARCHITECTURE.md docs/* .claude/* .agents/* scripts/antigravity-agents.sh .github/ISSUE_TEMPLATE/* .github/pull_request_template.md scripts/labels.sh scripts/check-labels.sh scripts/areas.sh crates/engine/examples/*
area:release|bfd4f2|Releasing, CI and the changelog||.github/workflows/* .github/actions/* scripts/release.sh scripts/release-check.sh scripts/release-root-check.sh scripts/test-release.sh scripts/check-changelog.sh scripts/changelog-draft.sh scripts/windows/* Cargo.toml

# The root Cargo.toml is in release: a release PR sets the version there, and
# that is how it gets area:release. A workspace dependency change gets it too.
#
# Left out of every area on purpose, as "# unmapped: <pattern>: <why>". The
# pattern matches as an area's does; scripts/check-labels.sh reads these lines.
# unmapped: CHANGELOG.md: every code PR adds a line, so it would put release on every PR
# unmapped: Cargo.lock: it follows a Cargo.toml change, whose file names the area
# unmapped: crates/*/Cargo.toml: a crate's dependencies change with the code that needs them
# unmapped: crates/app/src/handlers/mod.rs: it sends each message to its domain, so it changes with any of them
# unmapped: crates/app/src/handlers/tests.rs: most app PRs add a test there; the code tested names the area
# unmapped: .editorconfig: the repository's settings, in no area
# unmapped: .gitattributes: the repository's settings, in no area
# unmapped: .gitignore: the repository's settings, in no area
# unmapped: LICENSE-*: the licences

# The severity: findings, who is hurt. Worst first, which is how they score
# (CONTRIBUTING.md, "Findings and root causes", step 3). The finding form's
# dropdown copies these lines, checked by scripts/check-labels.sh.
sev:room|b60205|Can change what the room sees, or lose or misdirect a go or back press
sev:operator|d93f0b|Misleads the operator, blocks an action, or changes the plan unasked
sev:dev|fef2c0|Developer-facing: code shape, docs, tests, the harness

# The reach: findings, how what hurts is reached in use. Each has a weight in
# CONTRIBUTING.md ("Findings and root causes", step 3). The finding form's
# dropdown copies these lines but reach:contrived (CONTRIBUTING.md, "Findings
# and root causes", step 1); checked by scripts/check-labels.sh.
reach:normal|0052cc|Whoever the severity names (the operator; a developer for sev:dev) hits it doing their job
reach:unusual|5ebeff|Real but uncommon: odd media, after a crash, a slow disk or a mistyped key
reach:contrived|ededed|Only constructed inputs reach it, like year 99999 or two shows started in the same millisecond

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
