#!/usr/bin/env bash
# Checks that this release fixes at least one root cause (CONTRIBUTING.md, "Releasing"): a
# type:root issue closed as completed since the last release. The release script calls it and
# writes what it prints into the release commit:
#
#   note=$(scripts/release-root-check.sh "$@") || exit 1     # "$@" may hold --urgent REASON
#
# It prints the roots it found, one "- #N title" line each, and with --urgent the reason too;
# it fails when there is neither. --urgent asks GitHub all the same, so the note never says no
# root was fixed without having looked, and when GitHub can't be asked it says that instead. A
# reason that is blank, or only spaces, is refused like a missing one.
#
#   scripts/release-root-check.sh [--urgent REASON]
#
# Asks GitHub with gh for the last release as well as the roots, never the clone's own tags:
# a clone missing the newest one would count the roots of a past release again.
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

# Sets since_name, the latest release, and roots, the root causes fixed since it.
ask_github() {
    local release since
    release=$(gh release list --exclude-drafts --exclude-pre-releases --json tagName,createdAt,isLatest \
        --jq '.[] | select(.isLatest) | "\(.tagName) \(.createdAt)"') || return
    read -r since_name since <<<"${release:-start 1970-01-01T00:00:00Z}"
    [[ -n $release ]] || since_name="the start"
    roots=$(gh issue list --state closed --label type:root --search "closed:>=$since" --limit 100 \
        --json number,title,stateReason \
        --jq '.[] | select(.stateReason == "COMPLETED") | "- #\(.number) \(.title)"') || return
}

if ! ask_github; then
    echo "can't ask GitHub which root causes were fixed since the last release" >&2
    [[ -n $urgent ]] || exit 1
    echo "Urgent, without knowing which root causes were fixed (GitHub couldn't be asked): $urgent"
elif [[ -n $roots ]]; then
    [[ -z $urgent ]] || printf 'Urgent: %s\n\n' "$urgent"
    echo "Root causes fixed since $since_name:"
    echo "$roots"
elif [[ -n $urgent ]]; then
    echo "Urgent, with no root cause fixed since $since_name: $urgent"
else
    echo "no type:root issue was closed as completed since $since_name, and each release" \
        "fixes at least one root cause (CONTRIBUTING.md, \"Releasing\"): fix one first, or release" \
        "with --urgent \"<reason>\"" >&2
    exit 1
fi
