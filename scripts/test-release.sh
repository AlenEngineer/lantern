#!/usr/bin/env bash
# Tests scripts/release-check.sh, scripts/release.sh's one root fix per
# release (scripts/release-root-check.sh), scripts/check-changelog.sh and
# scripts/antigravity-agents.sh on small made-up changelogs, changes and
# agents, and that ci.yml's check job waits for every other job. Needs jq.
# Without the network, unless uv has to fetch PyYAML. CI runs it.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
fails=0

expect() { # NAME WANT GOT
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: want '$2', got '$3'"; fails=1; fi
}

# release-check.sh reads tags, so it runs in a repo of its own.
rel=$dir/rel
mkdir -p "$rel/scripts"
cp "$repo/scripts/release-check.sh" "$rel/scripts/"
git -C "$rel" init -q
git -C "$rel" -c user.name=t -c user.email=t@t commit -q --allow-empty -m base
git -C "$rel" tag v0.3.0
release() { # VERSION CHANGELOG_BODY
    printf '[workspace]\n\n[workspace.package]\nversion = "%s"\n' "$1" >"$rel/Cargo.toml"
    printf '# Changelog\n\n## [Unreleased]\n\n%s\n## [0.3.0] - 2026-11-13\n\n### Added\n\n- Old.\n' "$2" >"$rel/CHANGELOG.md"
    (cd "$rel" && scripts/release-check.sh 2>/dev/null) | sed -n 's/^release=//p' || true
    (cd "$rel" && scripts/release-check.sh >/dev/null 2>&1) || echo fail
}

expect "a released version is no release" "false" "$(release 0.3.0 '')"
expect "a new version with its section releases" "true" "$(release 0.4.0 $'## [0.4.0] - 2026-11-20\n\n### Added\n\n- New.\n')"
expect "a new version without its section fails" "fail" "$(release 0.4.0 '')"
expect "an undated section isn't enough" "fail" "$(release 0.4.0 $'## [0.4.0]\n')"
expect "a version below the last tag fails" "fail" "$(release 0.2.9 $'## [0.2.9] - 2026-11-20\n')"

# release.sh asks GitHub which type:root issues were closed since the last
# release. A gh on the PATH answers for it, and only the two queries written
# here: any other fails, as every one does while $dir/fake/down exists. It runs
# the query's own --jq on the issues in $dir/fake/issues. The release's date is
# not the date of the clone's v0.3.0 tag, which is made now. The cargo there
# updates nothing, and fails on any call but release.sh's own.
rs=$dir/rs
mkdir -p "$rs/scripts" "$dir/fake"
cp "$repo"/scripts/{release,release-check,release-root-check}.sh "$rs/scripts/"
cat >"$dir/fake/gh" <<'GH'
#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
[[ ! -e down ]] || exit 1
case "${*:1:$#-1}" in
"release list --exclude-drafts --exclude-pre-releases --json tagName,createdAt,isLatest --jq")
    answer='[{"tagName":"v0.2.1","createdAt":"2026-11-14T00:00:00Z","isLatest":false},
        {"tagName":"v0.3.0","createdAt":"2026-11-13T19:19:59Z","isLatest":true}]' ;;
"issue list --state closed --label type:root --search closed:>=2026-11-13T19:19:59Z --limit 100 --json number,title,stateReason --jq")
    answer=$(<issues) ;;
*) exit 1 ;;
esac
jq -r "${!#}" <<<"$answer"
GH
printf '#!/bin/sh\n[ "$*" = "update --workspace --quiet" ]\n' >"$dir/fake/cargo"
chmod +x "$dir/fake/gh" "$dir/fake/cargo"
git -C "$rs" init -q
git -C "$rs" config user.name t
git -C "$rs" config user.email t@t
printf '[workspace]\n\n[workspace.package]\nversion = "0.3.0"\n' >"$rs/Cargo.toml"
printf '# Changelog\n\n## [Unreleased]\n\n### Added\n\n- New.\n\n## [0.3.0] - 2026-11-13\n' >"$rs/CHANGELOG.md"
git -C "$rs" add -A
git -C "$rs" commit -q -m base
git -C "$rs" tag v0.3.0
git -C "$rs" switch -q -c release/v0.4.0
fixed='[{"number":480,"title":"One rule, one owner","stateReason":"COMPLETED"}]'
dropped='[{"number":577,"title":"Not worth it","stateReason":"NOT_PLANNED"}]'
released() { # ISSUES ARGS...: the release commit's message, or "refused"
    printf '%s' "$1" >"$dir/fake/issues"
    shift
    git -C "$rs" reset -q --hard v0.3.0
    if (cd "$rs" && PATH="$dir/fake:$PATH" scripts/release.sh "$@" >/dev/null 2>&1); then
        git -C "$rs" log -1 --format=%B
    else
        echo refused
    fi
}

expect "no root cause fixed since the last release refuses" refused "$(released '[]' 0.4.0)"
expect "a root cause closed as not planned isn't a fix" refused "$(released "$dropped" 0.4.0)"
expect "a root cause fixed is named in the release commit" \
    $'chore(release): v0.4.0\n\nRoot causes fixed since v0.3.0:\n- #480 One rule, one owner' \
    "$(released "$fixed" 0.4.0)"
expect "--urgent releases with none, and says why, trimmed" \
    $'chore(release): v0.4.0\n\nUrgent, with no root cause fixed since v0.3.0: the stage goes black' \
    "$(released '[]' 0.4.0 --urgent '  the stage goes black ')"
expect "--urgent still names a root cause that was fixed" \
    $'chore(release): v0.4.0\n\nUrgent: the stage goes black\n\nRoot causes fixed since v0.3.0:\n- #480 One rule, one owner' \
    "$(released "$fixed" 0.4.0 --urgent 'the stage goes black')"
# With a root to fall back on, so a blank reason taken as no --urgent would release.
expect "--urgent with a blank reason refuses" refused "$(released "$fixed" 0.4.0 --urgent '   ')"
touch "$dir/fake/down"
expect "GitHub out of reach refuses" refused "$(released "$fixed" 0.4.0)"
expect "--urgent releases with GitHub out of reach, and claims nothing about the roots" \
    $'chore(release): v0.4.0\n\nUrgent, without knowing which root causes were fixed (GitHub couldn\'t be asked): the stage goes black' \
    "$(released "$fixed" 0.4.0 --urgent 'the stage goes black')"

changelog() { # BODY: the Unreleased section's contents
    printf '# Changelog\n\n## [Unreleased]\n\n%s\n\n## [0.3.0] - 2026-11-13\n\n### Added\n\n- Old.\n' "$1" >"$dir/CHANGELOG.md"
}

# check-changelog.sh compares against a base commit, so it needs a repo.
git -C "$dir" init -q
git -C "$dir" -c user.name=t -c user.email=t@t commit -q --allow-empty -m base
changelog ''
git -C "$dir" add CHANGELOG.md
git -C "$dir" -c user.name=t -c user.email=t@t commit -q -m changelog
cp "$repo/scripts/check-changelog.sh" "$dir/"
mkdir -p "$dir/scripts" && mv "$dir/check-changelog.sh" "$dir/scripts/"
check() { (cd "$dir" && NO_CHANGELOG=${1:-} scripts/check-changelog.sh HEAD >/dev/null 2>&1) && echo pass || echo fail; }

expect "nothing changed needs no entry" pass "$(check)"
mkdir -p "$dir/docs" && echo x >"$dir/docs/a.md"
git -C "$dir" add docs
expect "docs need no entry" pass "$(check)"
mkdir -p "$dir/crates/app" && echo x >"$dir/crates/app/a.rs"
git -C "$dir" add crates
expect "code without an entry fails" fail "$(check)"
expect "code labelled no-changelog passes" pass "$(check 1)"
git -C "$dir" rm -q --cached -r crates && rm -r "$dir/crates"
mkdir -p "$dir/sources/bible" && echo x >"$dir/sources/bible/a.rs"
git -C "$dir" add sources
expect "a source without an entry fails" fail "$(check)"
git -C "$dir" -c user.name=t -c user.email=t@t commit -q -m code
git -C "$dir" mv sources/bible/a.rs a.rs
expect "a file moved out of the code counts" fail "$(check)"
changelog $'### Added\n\n- Drag to reorder.'
expect "code with an entry passes" pass "$(check)"

# antigravity-agents.sh writes and deletes only when asked to: its exit code,
# and the copies left, after each run on one agent and one copy with no source.
ag=$dir/ag
mkdir -p "$ag/scripts" "$ag/.claude/agents" "$ag/.agents/agents"
cp "$repo/scripts/antigravity-agents.sh" "$ag/scripts/"
printf -- '---\nname: a\ndescription: d\nmodel: opus\n---\nhi\n' >"$ag/.claude/agents/a.md"
echo by hand >"$ag/.agents/agents/orphan.md"
agents() { # ARGS...
    local status=0
    "$ag/scripts/antigravity-agents.sh" "$@" >/dev/null 2>&1 || status=$?
    (cd "$ag/.agents/agents" && echo "$status" *)
}
expect "a mistyped --check writes and deletes nothing" "2 orphan.md" "$(agents --chek)"
expect "an argument after --check is refused" "2 orphan.md" "$(agents --check now)"
expect "--check fails on a missing copy and an orphan, and leaves both" "1 orphan.md" "$(agents --check)"
expect "a write adds the copy and deletes the orphan" "0 a.md" "$(agents)"
expect "--check passes on what a write left" "0 a.md" "$(agents --check)"
echo 'no frontmatter' >"$ag/.claude/agents/a.md"
expect "an agent that can't be read fails" "1 a.md" "$(agents)"
expect "and its copy stays as it was" "name: a" "$(sed -n 2p "$ag/.agents/agents/a.md")"

# A CI job blocks a merge only when ci.yml's check job needs it (#539).
if python3 -c 'import yaml' 2>/dev/null; then
    python=(python3)
elif command -v uv >/dev/null; then
    python=(uv run -q --with pyyaml python)
else
    echo "checking ci.yml's jobs needs python3 with PyYAML, or uv: install one" >&2
    exit 1
fi
"${python[@]}" -c '
import sys, yaml
jobs = yaml.safe_load(open(sys.argv[1]))["jobs"]
needs, others = set(jobs["check"]["needs"]), jobs.keys() - {"check"}
name = "the check job of ci.yml needs every other job"
if needs != others:
    sys.exit(f"FAIL {name}: missing {sorted(others - needs)}, unknown {sorted(needs - others)}")
print(f"ok   {name}")
' "$repo/.github/workflows/ci.yml" || fails=1

# The workflows that run all this, when actionlint is installed (it also
# runs shellcheck on their scripts when that is).
if command -v actionlint >/dev/null; then
    if actionlint "$repo"/.github/workflows/*.yml; then echo "ok   workflows lint clean"; else fails=1; fi
else
    echo "skip workflows lint: actionlint isn't installed"
fi

if command -v shellcheck >/dev/null; then
    if shellcheck "$repo"/scripts/*.sh; then echo "ok   scripts lint clean"; else fails=1; fi
else
    echo "skip scripts lint: shellcheck isn't installed"
fi

exit $fails
