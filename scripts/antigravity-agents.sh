#!/usr/bin/env bash
# Writes .agents/agents/, Antigravity's copy of each subagent in .claude/agents/,
# which stays the one to edit. Antigravity skips an agent whose frontmatter has
# a key it doesn't take (Claude Code's `model:`, a one-line `tools:`), without a
# word, so the copy keeps only the keys known to load, `name` and `description`:
# it runs on the parent's model, with the parent's tools. A write also
# deletes each .md in .agents/agents/ with no agent of its name in
# .claude/agents/, one written there by hand too, and names it. With --check it
# writes and deletes nothing, prints each copy that differs and fails; CI runs it.
# Any other argument is refused.
#
#   scripts/antigravity-agents.sh [--check]
set -euo pipefail
cd "$(dirname "$0")/.."

check=0
if [[ $# -eq 1 && $1 == --check ]]; then
    check=1
elif (($#)); then
    echo "usage: $0 [--check]" >&2
    exit 2
fi

src=.claude/agents
dst=.agents/agents
fails=0

# The frontmatter is read with PyYAML: python3's own, or uv fetches it.
if python3 -c 'import yaml' 2>/dev/null; then
    python=(python3)
elif command -v uv >/dev/null; then
    python=(uv run -q --with pyyaml python)
else
    echo "reading the agents' frontmatter needs python3 with PyYAML, or uv: install one" >&2
    exit 1
fi

# The agent at $1 as Antigravity loads it: the allowed keys of its frontmatter,
# and a note under it naming the source. Python reads CRLF line endings as LF.
convert() {
    "${python[@]}" -c '
import re, sys, yaml
src = sys.argv[1]
text = open(src, encoding="utf-8").read()
parts = re.match(r"---[ \t]*\n(.*?)^---[ \t]*$\n?(.*)", text, re.S | re.M)
if not parts:
    sys.exit(f"{src} has no frontmatter between two --- lines")
try:
    front = yaml.safe_load("\n" + parts[1])  # so an error names the line in the file
except yaml.YAMLError as e:
    sys.exit(f"the frontmatter of {src} is not valid YAML: {e}")
if not isinstance(front, dict):
    sys.exit(f"the frontmatter of {src} is not a YAML mapping")
kept = {}
for key in ("name", "description"):
    if not isinstance(front.get(key), str):
        sys.exit(f"the frontmatter of {src} has no {key}, or one that is not a string")
    kept[key] = front[key]
print("---")
print(yaml.safe_dump(kept, sort_keys=False, allow_unicode=True, width=float("inf")), end="")
print("---\n")
print(f"<!-- Written by scripts/antigravity-agents.sh from {src}; edit that file instead. -->")
print(parts[2], end="")
' "$1"
}

shopt -s nullglob
for agent in "$src"/*.md; do
    out=$dst/$(basename "$agent")
    # Converted before anything is written, so an agent that can't be read
    # leaves its copy as it was.
    if ! want=$(convert "$agent"); then
        fails=1
    elif (( check )); then
        if ! diff --strip-trailing-cr "$out" <(printf '%s\n' "$want") >/dev/null 2>&1; then
            echo "$out differs from $agent: run scripts/antigravity-agents.sh" >&2
            fails=1
        fi
    else
        mkdir -p "$dst"
        printf '%s\n' "$want" >"$out"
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
        echo "deleted $out: it has no source in $src"
    fi
done

exit "$fails"
