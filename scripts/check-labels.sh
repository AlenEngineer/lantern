#!/usr/bin/env bash
# Checks that the issue forms, and the frontmatter of each skill and agent in
# .claude/, load as YAML, and that the forms' dropdowns copy scripts/labels.sh,
# the one list of labels: GitHub can't read that file, so the forms write the
# options out.
# The finding form's severities ("sev:<level>: <its meaning>"), reaches
# ("reach:<level>: <its meaning>", all but reach:contrived, as labels.sh says)
# and areas, and the root form's causes and areas, must be labels.sh's sev:,
# reach:, area: and cause: lines, in its order. And every tracked file is in an
# area or on labels.sh's unmapped list, each area has paths, and each path and
# unmapped pattern matches a file, so a new or moved directory can't quietly
# go unlabelled. Hyphenated findings pipeline status labels stay in
# CONTRIBUTING.md, scripts/labels.sh, scripts/file-finding.sh, .github/, and
# .claude/skills/, and plain-word ones stay out of --label/label: queries
# elsewhere. CI runs it; it prints each difference and fails.
#
#   scripts/check-labels.sh
#
# Needs bash 4.4 or later, for mapfile -d. macOS comes with 3.2.
if ((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] < 404)); then
    echo "$0 needs bash 4.4 or later; this is $BASH_VERSION" >&2
    exit 1
fi
set -euo pipefail
cd "$(dirname "$0")/.."

forms=.github/ISSUE_TEMPLATE
fails=0

# The YAML is read with PyYAML: python3's own, or uv fetches it.
if python3 -c 'import yaml' 2>/dev/null; then
    python=(python3)
elif command -v uv >/dev/null; then
    python=(uv run -q --with pyyaml python)
else
    echo "checking the YAML needs python3 with PyYAML, or uv: install one" >&2
    exit 1
fi

# Each form loads as YAML, and so does the frontmatter of each skill and agent.
# GitHub drops a form it can't parse without a word (mayordomo #77), and an
# unquoted ": " in a description breaks a skill's frontmatter (#549).
"${python[@]}" -c '
import re, sys, yaml
bad = 0
for path in sys.argv[1:]:
    text = open(path, encoding="utf-8").read()
    what = path
    if path.endswith(".md"):
        what = f"the frontmatter of {path}"
        front = re.match(r"---[ \t]*\n(.*?)^---[ \t]*$", text, re.S | re.M)
        if not front:
            print(f"{path} has no frontmatter between two --- lines", file=sys.stderr)
            bad = 1
            continue
        text = "\n" + front[1]  # so an error names the line in the file
    try:
        if not isinstance(yaml.safe_load(text), dict):
            print(f"{what} is not a YAML mapping", file=sys.stderr)
            bad = 1
    except yaml.YAMLError as e:
        print(f"{what} is not valid YAML: {e}", file=sys.stderr)
        bad = 1
sys.exit(bad)
' "$forms"/*.yml .claude/skills/*/SKILL.md .claude/agents/*.md || fails=1

# The label lines of one prefix, as name|description, in labels.sh's order.
labels() { sed -n "s/^\($1:[^|]*\)|[^|]*|\([^|]*\).*/\1|\2/p" scripts/labels.sh; }

# A dropdown's options, one per line: FORM ID. An option that YAML doesn't load
# as a string (`- sev:dev: ...` unquoted is a mapping) prints as what it is, so
# it matches no label. A form that isn't valid YAML, reported above, has none.
options() {
    "${python[@]}" -c '
import sys, yaml
try:
    form = yaml.safe_load(open(sys.argv[1], encoding="utf-8"))
except yaml.YAMLError:
    sys.exit(1)
for field in form["body"]:
    if field.get("id") == sys.argv[2]:
        for option in field["attributes"]["options"]:
            print(option if isinstance(option, str) else repr(option))
' "$forms/$1" "$2"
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
want_reach=$(meanings reach | grep -v '^reach:contrived:')
want_area=$(labels area | sed 's/^area:\([^|]*\)|.*/\1/')
want_cause=$(labels cause | cut -d'|' -f1)

same "finding.yml's severity" "$want_sev" "$(options finding.yml severity)"
same "finding.yml's reach" "$want_reach" "$(options finding.yml reach)"
same "finding.yml's area" "$want_area" "$(options finding.yml area)"
same "root.yml's cause" "$want_cause" "$(options root.yml cause)"
same "root.yml's area" "$want_area" "$(options root.yml area)"

[[ -n $want_sev && -n $want_reach && -n $want_area && -n $want_cause ]] ||
    { echo "scripts/labels.sh has no sev:, reach:, area: or cause: lines" >&2; fails=1; }

# Each area's paths, the fifth field, and the unmapped patterns
# ("# unmapped: <pattern>: <why>"): an area has at least one path, and each
# pattern matches a file.
mapfile -d '' -t files < <(git ls-files -z)
globs_all=()
matches_a_file() { # PATTERN
    local file
    for file in "${files[@]}"; do
        # shellcheck disable=SC2053 # the pattern is meant to match as a glob
        if [[ $file == $1 ]]; then
            return 0
        fi
    done
    return 1
}
while IFS='|' read -r name _ _ _ patterns; do
    [[ $name == area:* ]] || continue
    read -ra globs <<<"$patterns"
    if ((${#globs[@]} == 0)); then
        echo "$name has no paths in scripts/labels.sh" >&2
        fails=1
    fi
    for pattern in "${globs[@]}"; do
        if ! matches_a_file "$pattern"; then
            echo "$name's path $pattern matches no file in the repo" >&2
            fails=1
        fi
    done
    globs_all+=("${globs[@]}")
done <scripts/labels.sh
while IFS= read -r pattern; do
    if ! matches_a_file "$pattern"; then
        echo "the unmapped pattern $pattern matches no file in the repo" >&2
        fails=1
    fi
    globs_all+=("$pattern")
done < <(sed -n 's/^# unmapped: \([^:]*\): .*/\1/p' scripts/labels.sh)

# Every tracked file: in an area, or on the unmapped list.
for file in "${files[@]}"; do
    for pattern in "${globs_all[@]}"; do
        # shellcheck disable=SC2053 # the pattern is meant to match as a glob
        if [[ $file == $pattern ]]; then
            continue 2
        fi
    done
    echo "$file is in no area and not on the unmapped list in scripts/labels.sh" >&2
    fails=1
done

# Findings pipeline status labels from scripts/labels.sh: hyphenated labels
# (needs-5whys, candidate-root) must not appear outside CONTRIBUTING.md,
# scripts/labels.sh, scripts/check-labels.sh, scripts/file-finding.sh,
# .github/, and .claude/skills/; plain-word labels (rooted, scheduled) must
# not appear in --label / label: queries outside those paths.
mapfile -t status_labels < <(
    awk '
        /^# Where a finding or a root cause stands\./ { in_sec = 1; next }
        in_sec && /^$/ { in_sec = 0 }
        in_sec && /^[^#]/ { split($0, a, "|"); print a[1] }
    ' scripts/labels.sh
)
if ((${#status_labels[@]} == 0)); then
    echo "scripts/labels.sh has no status labels under '# Where a finding or a root cause stands.'" >&2
    fails=1
else
    hyphen_re=""
    plain_re=""
    for lbl in "${status_labels[@]}"; do
        if [[ $lbl == *-* ]]; then
            hyphen_re="${hyphen_re:+${hyphen_re}|}${lbl}"
        else
            plain_re="${plain_re:+${plain_re}|}${lbl}"
        fi
    done
    exempt=(
        .
        ':!CONTRIBUTING.md'
        ':!scripts/labels.sh'
        ':!scripts/check-labels.sh'
        ':!scripts/file-finding.sh'
        ':!.github/*'
        ':!.claude/skills/*'
    )
    if [[ -n $hyphen_re ]]; then
        rc=0
        LC_ALL=C git grep -InE -e "(^|[^[:alnum:]_-])(${hyphen_re})([^[:alnum:]_-]|$)" -- "${exempt[@]}" >&2 || rc=$?
        if ((rc == 0)); then
            echo "findings pipeline status label named outside CONTRIBUTING.md, scripts/labels.sh, .github/, and .claude/skills/" >&2
            fails=1
        elif ((rc > 1)); then
            echo "git grep failed while checking hyphenated status labels (exit $rc)" >&2
            fails=1
        fi
    fi
    if [[ -n $plain_re ]]; then
        rc=0
        LC_ALL=C git grep -InE -e "(--label(=|[[:space:]]+)|label:)([^[:space:]]*,)?['\"]?(${plain_re})([^[:alnum:]_-]|$)" -- "${exempt[@]}" >&2 || rc=$?
        if ((rc == 0)); then
            echo "findings pipeline status label queried outside CONTRIBUTING.md, scripts/labels.sh, .github/, and .claude/skills/" >&2
            fails=1
        elif ((rc > 1)); then
            echo "git grep failed while checking plain-word status label queries (exit $rc)" >&2
            fails=1
        fi
    fi
fi

((fails == 0)) && echo "the forms and the frontmatter are valid YAML, the forms copy scripts/labels.sh, every file is in an area or unmapped, and status-label guards pass"
exit $fails
