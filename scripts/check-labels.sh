#!/usr/bin/env bash
# Checks that the issue forms' dropdowns copy scripts/labels.sh, the one list
# of labels: GitHub can't read that file, so the forms write the options out.
# The finding form's severities ("sev:<level>: <its meaning>"), reaches
# ("reach:<level>: <its meaning>") and areas, and the root form's causes and
# areas, must be labels.sh's sev:, reach:, area: and cause: lines, in its
# order. And each area has paths, each of which matches a file in the repo, so
# a moved directory can't quietly stop scripts/areas.sh from labelling. CI runs
# it; it prints each difference and fails.
#
#   scripts/check-labels.sh
set -euo pipefail
cd "$(dirname "$0")/.."

forms=.github/ISSUE_TEMPLATE
fails=0

# The label lines of one prefix, as name|description, in labels.sh's order.
labels() { sed -n "s/^\($1:[^|]*\)|[^|]*|\([^|]*\).*/\1|\2/p" scripts/labels.sh; }

# A dropdown's options, one per line: FORM ID. Either `options: [a, b]` or a
# list of `- option` lines under `options:`; quotes are dropped.
options() {
    awk -v id="$2" '
        $1 == "id:" { inside = ($2 == id); listing = 0; next }
        inside && $1 == "options:" {
            if ($0 ~ /\[/) {
                line = $0; sub(/^[^[]*\[/, "", line); sub(/\].*/, "", line)
                n = split(line, parts, /, */)
                for (i = 1; i <= n; i++) print parts[i]
                inside = 0
            } else listing = 1
            next
        }
        listing && /^ *- / { line = $0; sub(/^ *- */, "", line); gsub(/^"|"$/, "", line); print line; next }
        listing { listing = 0; inside = 0 }
    ' "$forms/$1"
}

same() { # WHAT WANT GOT
    if [[ $2 != "$3" ]]; then
        echo "$1 doesn't copy scripts/labels.sh:" >&2
        { diff <(echo "$2") <(echo "$3") || true; } | sed -n 's/^</  labels.sh:/p; s/^>/  the form: /p' >&2
        fails=1
    fi
}

# A severity's or a reach's option is its label and its meaning, the meaning
# starting lower case.
meanings() {
    labels "$1" | while IFS='|' read -r name description; do
        echo "$name: ${description,}"
    done
}
want_sev=$(meanings sev)
want_reach=$(meanings reach)
want_area=$(labels area | sed 's/^area:\([^|]*\)|.*/\1/')
want_cause=$(labels cause | cut -d'|' -f1)

same "finding.yml's severity" "$want_sev" "$(options finding.yml severity)"
same "finding.yml's reach" "$want_reach" "$(options finding.yml reach)"
same "finding.yml's area" "$want_area" "$(options finding.yml area)"
same "root.yml's cause" "$want_cause" "$(options root.yml cause)"
same "root.yml's area" "$want_area" "$(options root.yml area)"

[[ -n $want_sev && -n $want_reach && -n $want_area && -n $want_cause ]] ||
    { echo "scripts/labels.sh has no sev:, reach:, area: or cause: lines" >&2; fails=1; }

# Each area's paths, the fifth field: at least one, and each matching a file.
files=$(git ls-files)
while IFS='|' read -r name _ _ _ patterns; do
    [[ $name == area:* ]] || continue
    read -ra globs <<<"$patterns"
    if ((${#globs[@]} == 0)); then
        echo "$name has no paths in scripts/labels.sh" >&2
        fails=1
    fi
    for pattern in "${globs[@]}"; do
        found=
        while IFS= read -r file; do
            # shellcheck disable=SC2053 # the pattern is meant to match as a glob
            if [[ $file == $pattern ]]; then
                found=1
                break
            fi
        done <<<"$files"
        if [[ -z $found ]]; then
            echo "$name's path $pattern matches no file in the repo" >&2
            fails=1
        fi
    done
done <scripts/labels.sh

((fails == 0)) && echo "the forms copy scripts/labels.sh, and every area's paths match files"
exit $fails
