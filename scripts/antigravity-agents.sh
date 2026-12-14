#!/usr/bin/env bash
# Writes .agents/agents/, Antigravity's copy of each subagent in .claude/agents/,
# which stays the one to edit. Antigravity skips an agent whose frontmatter has
# Claude Code's `model:` or a one-line `tools:`, without a word, so the copy
# drops both: it runs on the parent's model, with the parent's tools. With
# --check it writes nothing, prints each copy that differs and fails; CI runs it.
#
#   scripts/antigravity-agents.sh [--check]
set -euo pipefail
cd "$(dirname "$0")/.."

check=0
[[ ${1-} == --check ]] && check=1

src=.claude/agents
dst=.agents/agents
fails=0

# The agent at $1 as Antigravity loads it: no model: or tools: lines in its
# frontmatter, and a note under it naming the source.
convert() {
    awk -v src="$1" '
        NR == 1 && $0 == "---" { front = 1; print; next }
        front && $0 == "---" {
            front = 0; print
            print ""
            print "<!-- Written by scripts/antigravity-agents.sh from " src "; edit that file instead. -->"
            next
        }
        front && /^(model|tools):/ { skip = 1; next }
        front && skip && /^[[:space:]]/ { next }
        { skip = 0; print }
    ' "$1"
}

shopt -s nullglob
for agent in "$src"/*.md; do
    out=$dst/$(basename "$agent")
    if (( check )); then
        if ! diff -u "$out" <(convert "$agent") >/dev/null 2>&1; then
            echo "$out differs from $agent: run scripts/antigravity-agents.sh" >&2
            fails=1
        fi
    else
        mkdir -p "$dst"
        convert "$agent" >"$out"
    fi
done

# A copy whose source is gone.
for out in "$dst"/*.md; do
    [[ -e $src/$(basename "$out") ]] && continue
    if (( check )); then
        echo "$out has no source in $src: delete it" >&2
        fails=1
    else
        rm "$out"
    fi
done

exit "$fails"
