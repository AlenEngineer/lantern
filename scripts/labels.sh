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
type:finding|fbca04|Noticed by a review or an agent and not fixed on its PR: one finding per issue
type:root|5319e7|A root cause from a five-whys pass, with the findings it explains

# Where a finding or a root cause stands.
needs-5whys|e99695|A finding waiting for the next five-whys pass
candidate-root|f9d0c4|A finding whose cause is below the bar for a root, read again each pass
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
area:keys|bfd4f2|Keys, focus and what a press does||ui/src/App.svelte ui/src/dashboard/ShowView.svelte ui/src/dashboard/PlanView.svelte ui/src/dashboard/SearchPalette.svelte ui/src/dashboard/plan/Popover.svelte ui/src/dashboard/keys.ts ui/src/dashboard/keys.test.ts
area:search|bfd4f2|The search box, bangs and results||crates/searcher/* ui/src/dashboard/SearchPalette.svelte ui/src/dashboard/TranslationFilter.svelte
area:plan|bfd4f2|Plans: steps, sections, loops and the plan's file||crates/orchestrator/src/plan/* crates/orchestrator/src/history.rs crates/orchestrator/src/timing.rs crates/orchestrator/src/lib.rs crates/orchestrator/src/session.rs crates/app/src/plans.rs ui/src/dashboard/PlanView.svelte ui/src/dashboard/PlanPicker.svelte ui/src/dashboard/plan/*
area:show|bfd4f2|Show mode: the spine, the next press, detours and the way back||crates/orchestrator/src/show/* crates/orchestrator/src/session.rs crates/engine/src/run.rs crates/engine/src/lib.rs crates/engine/tests/show.rs crates/engine/tests/service_flow.rs crates/app/src/state.rs crates/app/src/snapshot.rs crates/app/src/commands.rs crates/app/src/ipc.rs crates/app/src/lib.rs crates/app/src/main.rs ui/src/App.svelte ui/src/dashboard/ShowView.svelte ui/src/dashboard/TopBar.svelte ui/src/dashboard/Monitor.svelte ui/src/dashboard/OverlayControls.svelte ui/src/dashboard/OverlaysPopover.svelte
area:stage|bfd4f2|The stage window and what the room sees||crates/showman/* crates/app/src/desktop.rs crates/engine/tests/stage_follows_plan.rs crates/engine/tests/fades.rs crates/engine/tests/outputs.rs ui/stage.html ui/src/stage.ts ui/src/StageApp.svelte ui/src/stage/*
area:media|bfd4f2|Video, sound, pictures, PDFs, decks and YouTube's player||crates/app/src/media.rs crates/app/src/youtube.html ui/src/dashboard/Thumb.svelte ui/src/dashboard/plan/MediaPreview.svelte ui/src/dashboard/plan/MusicPopover.svelte ui/src/stage/MediaStage.svelte ui/src/stage/YouTubeStage.svelte ui/src/stage/Picture.svelte ui/src/stage/playback.ts ui/src/stage/youtube.*
area:recovery|bfd4f2|A show's log, and picking a service up after a crash||crates/orchestrator/src/show/file.rs crates/orchestrator/src/show/tests.rs crates/engine/src/run.rs crates/engine/src/lib.rs crates/app/src/main.rs
area:remote|bfd4f2|The phone remote||crates/remote/* crates/app/src/remote.rs crates/app/src/guarded.rs
area:sources|bfd4f2|Sources: folders, Bibles, links, clocks, text, YouTube and image search||sources/* crates/resource/* crates/app/src/sources.rs crates/app/src/config.rs crates/app/src/guarded.rs ui/src/dashboard/SettingsModal.svelte
area:harness|bfd4f2|scripts/e2e.sh, its scripts and the tests' helpers||scripts/e2e.sh scripts/e2e/* scripts/isolated.sh scripts/test-isolated.sh scripts/windows/shot.* .claude/skills/run-lantern/*
area:ui|bfd4f2|The shared widgets, theme, fonts and webview shell||ui/index.html ui/package.json ui/svelte.config.js ui/tsconfig.json ui/vite.config.ts ui/src/main.ts ui/src/vite-env.d.ts ui/src/lib/* ui/src/dashboard/Icon.svelte ui/src/dashboard/Select.svelte ui/src/dashboard/util.svelte.ts crates/app/build.rs crates/app/tauri.conf.json crates/app/capabilities/* crates/app/icons/*
area:docs|bfd4f2|The docs, the skills and the agents||README.md AGENTS.md CLAUDE.md CONTRIBUTING.md ARCHITECTURE.md docs/* .claude/* .agents/* scripts/antigravity-agents.sh .github/ISSUE_TEMPLATE/* .github/pull_request_template.md scripts/labels.sh scripts/check-labels.sh scripts/check-docs.sh scripts/areas.sh scripts/file-finding.sh scripts/five-whys-check.sh scripts/merge-gate.sh
area:release|bfd4f2|Releasing, CI and the changelog||.github/workflows/* .github/actions/* scripts/release.sh scripts/release-check.sh scripts/release-root-check.sh scripts/test-release.sh scripts/check-changelog.sh scripts/changelog-draft.sh scripts/windows/* Cargo.toml clippy.toml

# The root Cargo.toml is in release: a release PR sets the version there, and
# that is how it gets area:release. A workspace dependency change gets it too.
#
# Left out of every area on purpose, as "# unmapped: <pattern>: <why>". The
# pattern matches as an area's does; scripts/check-labels.sh reads these lines.
# unmapped: CHANGELOG.md: every code PR adds a line, so it would put release on every PR
# unmapped: Cargo.lock: it follows a Cargo.toml change, whose file names the area
# unmapped: ui/bun.lock: it follows a ui/package.json change, which is already in area:ui
# unmapped: crates/*/Cargo.toml: a crate's dependencies change with the code that needs them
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

# The reach: findings, how what hurts is reached in use. Who does the reaching
# is the operator, or for sev:dev a developer. Three questions, in this order:
# 1. Can a person do it, at a person's speed, with the controls and files the
#    app gives them? No is contrived.
# 2. Does it need something the app can't make today (CONTRIBUTING.md, "What
#    the app can't make today")? Yes is unusual at most, and never a must-fix.
# 3. Must something be off first, a fault or an odd input? No is normal,
#    however seldom it happens; yes is unusual, however often. For sev:dev,
#    someone breaking a written rule or making a slip first is something off.
# A reach other than contrived comes with its steps: what the person does,
# control by control, from a state the app can be in. A finding nobody can
# write steps for is contrived.
#
# Each has a weight in CONTRIBUTING.md ("Findings and root causes", step 3). The
# finding form's dropdown copies these lines but reach:contrived
# (CONTRIBUTING.md, "Findings and root causes", step 1); checked by
# scripts/check-labels.sh.
reach:normal|0052cc|Ordinary use (for sev:dev, ordinary dev work) reaches it with no fault or odd input first
reach:unusual|5ebeff|Real, but needs a fault or odd input first: a crash, a slow disk, odd media, a mistyped key
reach:contrived|ededed|Only constructed inputs reach it, like year 99999 or two shows started in the same millisecond

# The kind of cause: root causes, one each. The root form's dropdown copies the
# names, checked by scripts/check-labels.sh.
cause:no-owner|d4c5f9|No single owner for a state or a decision
cause:rule-duplicated|d4c5f9|One rule written in several places
cause:unstated-assumption|d4c5f9|An assumption never written down
cause:unbounded-dependency|d4c5f9|A dependency whose time or cost has no bound
cause:harness-blind|d4c5f9|The checks can't see it
cause:process|d4c5f9|How the work is done, not the code

# How issues and PRs are closed or merged.
wontfix|ffffff|Decided against: closed with a one-line reason
no-changelog|cfd3d7|No changelog entry needed: nobody would notice this change (a refactor, tests)

# Kept from before.
documentation|0075ca|Improvements or additions to documentation
accessibility|f143ab|Barrier affecting people with disabilities
duplicate|cfd3d7|This issue or pull request already exists
good first issue|7057ff|Good for newcomers
help wanted|008672|Extra attention is needed
invalid|e4e669|This doesn't seem right
question|d876e3|Further information is requested
LABELS
