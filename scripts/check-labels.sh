#!/usr/bin/env bash
# Checks that the issue forms' dropdowns copy scripts/labels.sh, the one list
# of labels: GitHub can't read that file, so the forms write the options out.
# The finding form's severities ("sev:<level>: <its meaning>") and areas, and
# the root form's causes and areas, must be labels.sh's sev:, area: and cause:
# lines, in its order. CI runs it; it prints each difference and fails.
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

# A severity's option is its label and its meaning, the meaning starting lower case.
want_sev=$(labels sev | while IFS='|' read -r name description; do
    echo "$name: ${description,}"
done)
want_area=$(labels area | sed 's/^area:\([^|]*\)|.*/\1/')
want_cause=$(labels cause | cut -d'|' -f1)

same "finding.yml's severity" "$want_sev" "$(options finding.yml severity)"
same "finding.yml's area" "$want_area" "$(options finding.yml area)"
same "root.yml's cause" "$want_cause" "$(options root.yml cause)"
same "root.yml's area" "$want_area" "$(options root.yml area)"

[[ -n $want_sev && -n $want_area && -n $want_cause ]] ||
    { echo "scripts/labels.sh has no sev:, area: or cause: lines" >&2; fails=1; }
((fails == 0)) && echo "the forms copy scripts/labels.sh"
exit $fails
