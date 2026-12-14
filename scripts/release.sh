#!/usr/bin/env bash
# Writes a release PR's one commit: sets the version in Cargo.toml's
# [workspace.package] (every crate inherits it), and moves the CHANGELOG's
# Unreleased entries under "## [X.Y.Z] - today". Run it on a new branch,
# then open the PR with `gh pr create --fill`. Merging it releases:
# release.yml sees the new version, tags it and publishes the builds
# (scripts/release-check.sh).
#
#   git switch -c release/v0.8.0 origin/main
#   scripts/release.sh 0.8.0
#   scripts/release.sh 0.8.0 --urgent "a PDF's pages go black on every turn"
#
# Each release fixes at least one root cause (CONTRIBUTING.md, "Releasing"):
# this refuses unless a type:root issue was closed as completed since the
# last tag, which it asks GitHub with gh, and names those in the commit.
# --urgent releases without one, and writes the reason there instead.
#
# The version is a choice: before 1.0, a minor version for anything added
# or changed, a patch for fixes alone.
set -euo pipefail

usage="usage: $0 X.Y.Z [--urgent REASON]"
version=
urgent=
while (($#)); do
    case $1 in
    --urgent)
        [[ -n ${2:-} ]] || { echo "$usage" >&2; exit 2; }
        urgent=$2
        shift 2
        ;;
    *)
        [[ -z $version ]] || { echo "$usage" >&2; exit 2; }
        version=$1
        shift
        ;;
    esac
done
[[ -n $version ]] || { echo "$usage" >&2; exit 2; }
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not a version: $version" >&2; exit 2; }
cd "$(dirname "$0")/.."

[[ $(git branch --show-current) != main ]] || { echo "make a branch for the release PR first" >&2; exit 1; }
[[ -z $(git status --porcelain --untracked-files=no) ]] || { echo "commit or stash your changes first" >&2; exit 1; }
! git rev-parse -q --verify "refs/tags/v$version" >/dev/null || { echo "v$version already exists" >&2; exit 1; }
grep -q '^## \[Unreleased\]' CHANGELOG.md || { echo "CHANGELOG.md has no Unreleased section" >&2; exit 1; }

latest=$(git tag -l 'v[0-9]*.[0-9]*.[0-9]*' | sort -V | tail -n 1)
if [[ -n $urgent ]]; then
    note="Urgent, with no root cause fixed since ${latest:-the start}: $urgent"
else
    since=1970-01-01T00:00:00+00:00
    [[ -z $latest ]] || since=$(git log -1 --format=%cI "$latest")
    roots=$(gh issue list --state closed --label type:root --search "closed:>=$since" --limit 100 \
        --json number,title,stateReason \
        --jq '.[] | select(.stateReason == "COMPLETED") | "- #\(.number) \(.title)"') ||
        { echo "can't ask GitHub which root causes were fixed since ${latest:-the start}" >&2; exit 1; }
    if [[ -z $roots ]]; then
        echo "no type:root issue was closed as completed since ${latest:-the start}, and each release fixes" \
            "at least one root cause (CONTRIBUTING.md, \"Releasing\"): fix one first, or release with" \
            "--urgent \"<reason>\"" >&2
        exit 1
    fi
    note="Root causes fixed since ${latest:-the start}:"$'\n'"$roots"
fi

sed -i "/^\[workspace.package\]/,/^\[/ s/^version = \".*\"/version = \"$version\"/" Cargo.toml
cargo update --workspace --quiet
sed -i "s/^## \[Unreleased\]/## [Unreleased]\n\n## [$version] - $(date +%F)/" CHANGELOG.md

scripts/release-check.sh >/dev/null
git commit --quiet -am "chore(release): v$version" -m "$note"
echo "Committed v$version:"
echo "$note"
echo "Push the branch and open its PR with \`gh pr create --fill\`, so the merge keeps that; merging it releases."
