#!/usr/bin/env bash
# Checks that this release fixes at least one root cause (CONTRIBUTING.md, "Releasing"): a
# type:root issue closed as completed since the last tag. The release script calls it and
# writes what it prints into the release commit:
#
#   note=$(scripts/release-root-check.sh "$@") || exit 1     # "$@" may hold --urgent REASON
#
# It prints the roots it found, one "- #N title" line each, or with --urgent the reason for
# releasing without one; it fails when there is neither. A reason that is blank, or only
# spaces, is refused like a missing one.
#
#   scripts/release-root-check.sh [--urgent REASON]
#
# Asks GitHub with gh; reads the tags from git (git fetch --tags).
set -euo pipefail

usage="usage: $0 [--urgent REASON]"
urgent=
while (($#)); do
    case $1 in
    --urgent)
        (($# >= 2)) || { echo "$usage" >&2; exit 2; }
        urgent=$2
        urgent=${urgent#"${urgent%%[![:space:]]*}"}
        urgent=${urgent%"${urgent##*[![:space:]]}"}
        [[ -n $urgent ]] || { echo "--urgent needs a reason that isn't blank" >&2; exit 2; }
        shift 2
        ;;
    *)
        echo "$usage" >&2
        exit 2
        ;;
    esac
done

latest=$(git tag -l 'v[0-9]*.[0-9]*.[0-9]*' | sort -V | tail -n 1)
if [[ -n $urgent ]]; then
    echo "Urgent, with no root cause fixed since ${latest:-the start}: $urgent"
    exit 0
fi

since=1970-01-01T00:00:00+00:00
[[ -z $latest ]] || since=$(git log -1 --format=%cI "$latest")
roots=$(gh issue list --state closed --label type:root --search "closed:>=$since" --limit 100 \
    --json number,title,stateReason \
    --jq '.[] | select(.stateReason == "COMPLETED") | "- #\(.number) \(.title)"') ||
    { echo "can't ask GitHub which root causes were fixed since ${latest:-the start}" >&2; exit 1; }
if [[ -z $roots ]]; then
    echo "no type:root issue was closed as completed since ${latest:-the start}, and each release" \
        "fixes at least one root cause (CONTRIBUTING.md, \"Releasing\"): fix one first, or release" \
        "with --urgent \"<reason>\"" >&2
    exit 1
fi
echo "Root causes fixed since ${latest:-the start}:"
echo "$roots"
