#!/usr/bin/env bash
# Tests scripts/release-check.sh, scripts/release.sh's one root fix per
# release (scripts/release-root-check.sh), scripts/check-changelog.sh and
# scripts/antigravity-agents.sh on small made-up changelogs, changes and
# agents, scripts/check-labels.sh's status-label guards, scripts/check-docs.sh,
# scripts/file-finding.sh and scripts/five-whys-check.sh on a copy of the repo,
# scripts/merge-gate.sh on made-up PRs, and that ci.yml's check job waits for
# every other job, every workflow's jobs have a timeout, and every workflow_run
# names a workflow there is. Needs jq, and bash 4.4 or later for the status-label guards,
# skipped on an older one. Without the network, unless uv has to fetch PyYAML.
# CI runs it.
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

# check-labels.sh reads the whole repo, so it runs on a copy, where docs/new.md
# holds the lines under test: its exit code, and the lines of docs/new.md that
# it names.
lab=$dir/lab
mkdir -p "$lab"
(cd "$repo" && git ls-files -z | xargs -0 tar -cf -) | tar -xf - -C "$lab"
git -C "$lab" init -q
touch "$lab/docs/new.md"
git -C "$lab" add -A
guards() { # LINES...
    local status=0 out
    printf '%s\n' "$@" >"$lab/docs/new.md"
    out=$("$lab/scripts/check-labels.sh" 2>&1) || status=$?
    { echo "$status"; sed -n 's/^docs\/new\.md:\([0-9]*\):.*/\1/p' <<<"$out"; } | paste -sd' ' -
}
if ((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] >= 404)); then
    expect "a status label's plain word in prose passes" 0 "$(guards 'The talk is scheduled, its label: rooted.')"
    expect "a hyphenated status label named in a doc fails" "1 1" "$(guards 'It waits as needs-5whys.')"
    expect "a plain status label in a flag or a query fails" "1 1 2 3 4 5 6 7" "$(guards \
        'gh issue list --label rooted' 'gh issue list --label=type:root,scheduled' \
        'gh issue edit 1 --add-label rooted' 'gh issue edit 1 --remove-label "scheduled"' \
        'gh issue list -l rooted' 'gh issue list --search label:"scheduled"' \
        'gh issue list --search "-label:\"scheduled\""')"
else
    echo "skip the status-label guards: check-labels.sh needs bash 4.4 or later"
fi

# check-docs.sh, in the same copy: its exit code, and the lines of docs/new.md
# it names. The mode is a variable, or the check would find it here.
mode=Live
retired() { # TEXT
    local status=0 out
    printf '%b\n' "$1" >"$lab/docs/new.md"
    out=$("$lab/scripts/check-docs.sh" 2>&1) || status=$?
    { echo "$status"; sed -n 's/^docs\/new\.md:\([0-9]*\):.*/\1/p' <<<"$out"; } | paste -sd' ' -
}
git -C "$lab" config color.ui always
expect "no retired phrase passes, nor a name in backticks" 0 "$(retired "Shown in \`$mode\`, or live.")"
expect "retired phrases fail, one starting a sentence too" "1 1 2" "$(retired "Shown in $mode.\nIn $mode, no.")"
expect "a phrase wrapped in a comment, a quote or a CRLF file fails" "1 1 3 5" \
    "$(retired "/// in\n/// $mode\n> > or\n> > $mode\nwith\r\n$mode")"
sed -i.bak 's/^## Glossary/## Words/' "$lab/ARCHITECTURE.md"
expect "a left-out section that is gone fails" 1 "$(retired clean)"
mv "$lab/ARCHITECTURE.md.bak" "$lab/ARCHITECTURE.md"

# file-finding.sh, in the same copy: what it asks gh for, and its exit code.
# The gh here prints the arguments of an issue create, and fails on any other.
mkdir -p "$dir/fake-create"
cat >"$dir/fake-create/gh" <<'GH'
#!/usr/bin/env bash
[[ "$1 $2" == "issue create" ]] || exit 1
printf '<%s>' "$@"
GH
chmod +x "$dir/fake-create/gh"
# shellcheck disable=SC2016 # nothing may expand the title
printf '%s\n' 'A `go` press costs $$5' >"$lab/title"
echo "Seen on #1." >"$lab/body"
filed() { # LABELS...
    local status=0
    (cd "$lab" && PATH="$dir/fake-create:$PATH" scripts/file-finding.sh title body "$@" 2>/dev/null) || status=$?
    echo "$status"
}
# shellcheck disable=SC2016
expect "a finding is filed with its title as written and every label" \
    "<issue><create><--title><A \`go\` press costs \$\$5><--body-file><$(realpath "$lab/body")><--label><type:finding><--label><needs-5whys><--label><area:show><--label><sev:room><--label><reach:normal>0" \
    "$(filed area:show sev:room reach:normal)"
for label in candidate-root rooted scheduled type:root wontfix area:nope; do
    expect "a finding with $label is refused" 2 "$(filed area:show sev:room reach:normal "$label")"
done
expect "a finding with reach:contrived is refused" 2 "$(filed area:show sev:room reach:contrived)"

# five-whys-check.sh, in the same copy, on made-up open findings: its exit code,
# its verdict and the signals behind it. The gh here answers only the script's
# own two queries, each from its own file (findings, or issues for --rank), and
# fails on any other call, as it does when that file is missing.
mkdir -p "$dir/fake-whys"
cat >"$dir/fake-whys/gh" <<'GH'
#!/usr/bin/env bash
case "$*" in
"issue list --label needs-5whys --state open -L 500 --json number,labels,createdAt") answer=findings ;;
"issue list --state all -L 10000 --json number,title,body,state,labels") answer=issues ;;
*) exit 1 ;;
esac
cat "$(dirname "$0")/$answer"
GH
chmod +x "$dir/fake-whys/gh"
whys() { # "COUNT DAYS_OLD LABEL,LABEL..."...
    local status=0 out
    printf '%s\n' "$@" | jq -Rn '[inputs | split(" ") as [$n, $days, $labels] | range($n | tonumber) |
        {number: ., createdAt: (now - ($days | tonumber) * 86400 | floor | todate),
         labels: ($labels | split(",") | map({name: .}))}]' >"$dir/fake-whys/findings"
    out=$(cd "$lab" && PATH="$dir/fake-whys:$PATH" scripts/five-whys-check.sh) || status=$?
    # "due | ... | triggers: score 20 (>=20), area ..." is "due score area".
    echo "$status ${out%% *}$(sed -n 's/.*triggers: //p' <<<"$out" | tr ',' '\n' | awk '{printf " %s", $1}')"
}
# A contrived finding scores 0, and sev:dev has no age limit, so each case below
# moves one signal alone; the two "just under" cases hold all four at once.
none=sev:dev,reach:contrived
expect "five whys: no findings is ok" "0 ok" "$(whys "0 0 $none")"
expect "five whys: just under every due line is ok" "0 ok" \
    "$(whys '3 6 sev:room,reach:normal,area:show' '1 0 sev:dev,reach:unusual' "15 99 $none")"
expect "five whys: just under every overdue line is due" "1 due score area oldest count" \
    "$(whys '4 13 sev:room,reach:normal,area:show' '1 0 sev:dev,reach:unusual,area:show' '4 0 sev:dev,reach:unusual' "20 99 $none")"
while IFS='|' read -r want findings; do
    expect "five whys: $findings is $want" "1 $want" "$(whys "$findings")"
done <<CASES
due score|5 0 sev:operator,reach:normal
due area|4 0 $none,area:show
due oldest|1 7 sev:operator,reach:contrived
due count|20 0 $none
overdue score|5 0 sev:room,reach:normal
overdue area|6 0 $none,area:show
overdue oldest|1 14 sev:room,reach:contrived
overdue count|30 0 $none
CASES

# --rank, on made-up issues, one per line: NUMBER|STATE|LABELS|BODY, titled "tN",
# newest first, as gh lists them. A ~ in a body ends a line, as GitHub does, with a CRLF.
ranked() { # ARGS...: the list on one line, then the exit code
    local status=0 out
    out=$(cd "$lab" && PATH="$dir/fake-whys:$PATH" scripts/five-whys-check.sh "$@" 2>"$dir/unscored") || status=$?
    echo "$(sed -n 's/^\([0-9]*\. .*\)/\1;/p' <<<"$out" | paste -sd' ' -) $status"
}
jq -Rn '[inputs | split("|") as [$n, $state, $labels, $body] |
    {number: ($n | tonumber), title: "t\($n)", state: $state, body: ($body | gsub("~"; "\r\n")),
     labels: ($labels | split(",") | map({name: .}))}]' >"$dir/fake-whys/issues" <<'ISSUES'
30|OPEN|type:root|- [ ] #2 a~- [ ] #2 b
29|OPEN|type:root|- [ ] #4 a~- [ ] #4 b~- [ ] #4 c~- [ ] #4 d
27|OPEN|type:root|- [ ] a (sev:operator, reach:unusual)~- [ ] b (sev:dev, reach:unusual)~- [ ] #3 c
26|OPEN|type:root|- [ ] #7 a (reach:unusual)
25|CLOSED|type:root|- [ ] #1 a
24|OPEN|type:root,scheduled|- [x] #1 fixed~- [ ] #3 a~- [ ] a leftover (sev:operator, reach:unusual)
23|OPEN|type:root|- [ ] #2 a
22|OPEN|type:root|- [ ] #5 a~- [ ] #5 b~- [ ] #5 c
21|OPEN|type:root|- [ ] #4 a~- [ ] #5 b~- [ ] #6 contrived
20|OPEN|type:root|- [ ] #4 a~- [ ] #5 b
11|OPEN|type:root|- [x] #1 fixed~- [ ] #6 contrived
10|OPEN|type:root|- [ ] no labels, though it names #1~- [ ] #7 no reach
7|OPEN|sev:room|
6|OPEN|sev:room,reach:contrived|
5|CLOSED|sev:dev,reach:unusual|
4|CLOSED|sev:dev,reach:normal|
3|CLOSED|sev:operator,reach:normal|
2|CLOSED|sev:room,reach:unusual|
1|CLOSED|sev:room,reach:normal|
ISSUES
expect "rank: by room and operator score, then developers', worst severity, most findings, oldest; unscored roots last" \
    "1. #27: t27 (6, dev 1); 2. #30: t30 (6, dev 0); 3. #24: t24 (6, dev 0); 4. #23: t23 (3, dev 0); 5. #26: t26 (3, dev 0); 6. #29: t29 (0, dev 8); 7. #22: t22 (0, dev 3); 8. #20: t20 (0, dev 3); 9. #21: t21 (0, dev 3); 10. #10: t10; 11. #11: t11; 0" \
    "$(ranked --rank)"
expect "rank: names the roots with boxes it can't score" "#10 (2)" "$(sed 's/.*not scored: //' "$dir/unscored")"
expect "a mistyped --rank is refused" " 2" "$(ranked --rnk)"
rm "$dir/fake-whys/findings"
expect "five whys: GitHub out of reach is an error, not ok or due" 2 \
    "$(cd "$lab" && PATH="$dir/fake-whys:$PATH" scripts/five-whys-check.sh >/dev/null 2>&1; echo $?)"

# merge-gate.sh, on one made-up PR that nothing stands in the way of, and one jq
# change to it per case: its exit code, and the kinds of what is in the way. The
# gh here answers only the script's own query, and fails while the PR is missing.
# The git is the real one, in a repo with the case's .was where the PR left main, .now at
# its head, and a test main gained since. The content of lost.rs is missing, and reading a
# head pushed as "d" kills it.
mkdir -p "$dir/fake-gate"
cat >"$dir/fake-gate/gh" <<'GH'
#!/usr/bin/env bash
[[ "$*" == "pr view 7 --json body,additions,deletions,changedFiles,baseRefOid,headRefOid,commits,comments,files,closingIssuesReferences" ]] || exit 1
cat "$(dirname "$0")/pr"
GH
cat >"$dir/fake-gate/git" <<GIT
#!/usr/bin/env bash
[[ "\$*" != *grep*dddddddd* ]] || kill -9 \$\$
exec "$(command -v git)" -C "$dir/gated" -c remote.origin.url=. -c grep.lineNumber=true "\${@/#[a-e][a-e][a-e][a-e][a-e][a-e][a-e][a-e]*/head}"
GIT
chmod +x "$dir/fake-gate/gh" "$dir/fake-gate/git"
git init -q --bare "$dir/gated"
cat >"$dir/gate.jq" <<'JQ'
def oid($c): $c * 40;
def say($text): .comments += [{authorAssociation: "OWNER", body: $text}];
def unsay($start): .comments |= map(select(.body | startswith($start) | not));
def row($row): (.comments[] | select(.body | startswith("## Finding ledger")).body) += "\n| \($row)"; # with no closing pipe
def check($verdict; $rows): say("R2-S at bbbbbbb: \($verdict)\n\n| ID | Same as | Severity | Reach | Blocks | Steps |\n|---|---|---|---|---|---|\n\($rows | map("| \(.) | F7, \\| |\n") | add)");
def finds($rows): say("R2-D at bbbbbbb: 1 finding\n\n- **R2-D1** | x") | row("R2-D1 | x | fixed") | check("file"; $rows);
def desc($old; $new): if .body | contains($old) then .body |= (split($old) | join($new)) else error("no \($old)") end;
def push($c): .commits += [{oid: oid($c)}] | .headRefOid = oid($c);
def grown($size): .additions = 81 | desc("+80 −5"; "+81 −5\($size)");
def went($names): .was["a.rs"] = ($names | map("#[test]\nfn \(.)() {}\n") | add) | say("R2-T at bbbbbbb: none");
def says($line): desc("## Reviews"; "## Verification\r\n\r\n\($line)\r\n\r\n## Reviews");
{additions: 80, deletions: 5, changedFiles: 1, baseRefOid: "base", was: {}, now: {}, files: [{path: "docs/a.md"}], closingIssuesReferences: [],
 commits: [], comments: [],
 body: "## Change\r\n\r\nSize: estimated ~20–40 (±10) lines; now +80 −5 across 1 file.\r\n\r\n## Reviews\r\n\r\n- Behaviour: R1, R2\r\n- Rounds: 2\r\n- Not reviewed: <!-- why -->\r\n- Findings: none\r\n"}
| push("a") | push("b")
| say("# R1-B at `aaaaaaa`: 1 finding\n\n- **R1-B1** | It breaks.") | say("# R1-D at `aaaaaaa`: none")
| say("# R1-S at `aaaaaaa`: must-fix\n\n| R1-B1 | – | sev:room | reach:normal | yes | Press Next. |")
| say("## Finding ledger\n\n| ID | Finding | State |\n|---|---|---|\n| R1-B1 | a \\| b | fixed (R2-B) |")
| say("Fix for R1-B1") | say("R2-B at bbbbbbb: none\n\n- **R1-B1** | `dealt with` | x") | say("R2-D at bbbbbbb: none")
JQ
# The Size line's ending for must-fixes' growth, as CONTRIBUTING.md writes it.
# shellcheck disable=SC2016 # the backticks are Markdown's
ending=$(sed -n 's/.*`\(; must-fixes only[^`]*\)`.*/\1/p' "$repo/CONTRIBUTING.md")
gate() { # JQ_CHANGE
    local status=0 out
    jq -n --arg ending "$ending" "$(<"$dir/gate.jq") | $1" >"$dir/fake-gate/pr"
    jq -r '(["base", .was, ""], ["head", .now, "from refs/heads/base\n"],
        ["base", .was + {"main.rs": "#[test]\nfn m() {}"}, ""]) as [$ref, $files, $from] |
        "commit refs/heads/\($ref)\ncommitter t <t@t> 0 +0000\ndata 0\n\($from)deleteall", ($files | to_entries[] |
        "M 644 inline \(.key)\ndata \(.value | utf8bytelength)\n\(.value)")' "$dir/fake-gate/pr" |
        git -C "$dir/gated" fast-import --quiet --force
    ! lost=$(git -C "$dir/gated" rev-parse -q --verify base:lost.rs) || rm "$dir/gated/objects/${lost:0:2}/${lost:2}"
    out=$(PATH="$dir/fake-gate:$PATH" "$repo/scripts/merge-gate.sh" 7 2>/dev/null) || status=$?
    { echo "$status"; sed -n 's/^\([a-z-]*\): .*/\1/p' <<<"$out"; } | paste -sd' ' -
}
printed=""
while IFS='~' read -r want name change; do
    got=$(gate "$change")
    expect "merge gate: $name" "$want" "$got"
    printed+=" $got"
done <<'CASES'
0~a clean second round passes~.
1 heading report~a report in another form~unsay("R2-D") | say("# R2-D: Design review of PR #7")
1 report~no reviews at all~.comments = []
1 report report report report~no behaviour or design report in any round~.comments |= map(select(.body | test("^(# )?R[12]-") | not)) | say("R1-C at aaaaaaa: none") | say("R2-C at bbbbbbb: none")
1 report report~no first round~.comments |= map(select(.body | test("^# R1-") | not))
1 report report~a round nobody posted~push("c") | say("R4-B at ccccccc: none") | say("R4-D at ccccccc: none")
1 report~a stranger's report doesn't count~(.comments[-1].authorAssociation) = "NONE"
1 report~no tests review of a changed test~.files = [{path: "crates/engine/tests/show.rs"}]
1 report~no tests review of a changed test script~.files = [{path: "scripts/test-release.sh"}]
1 report~no tests review of a changed harness~.files = [{path: "scripts/isolated.sh"}]
1 report~no tests review when GitHub left files out~.changedFiles = 101
1 report~no contract review of a PR that closes an issue~.closingIssuesReferences = [{number: 1}]
1 report report report~every lens the description says ran~desc("- Rounds"; "- Tests: R2\r\n- Resilience: R2\r\n- Contract: R2\r\n- Rounds")
1 report~a lens that ran once and not again~say("R1-R at aaaaaaa: none")
0~a round called void needs no full set~push("c") | say("R3-D at ccccccc: 1 finding\n\n- **R3-D1** | x") | row("R3-D1 | x | filed #9") | say("R3-S at ccccccc: must-fix\n\n| R3-T1 | | | | yes | x |") | row("R3-T1 | x | fixed") | say("R4-B at ccccccc: none") | say("R4-D at ccccccc: none") | desc("Rounds: 2"; "Rounds: 4 (R3 void)")
1 commit~a fix pushed and re-checked by one lens in the same round~push("c") | say("R2-D at ccccccc: none")
1 commit commit~two commits after the last round~push("c") | push("e")
0~a commit after the last round, listed with why~push("c") | desc("Not reviewed:"; "Not reviewed: `ccccccc`: merges main")
1 commit~a commit after the last round, listed without why~push("c") | desc("Not reviewed:"; "Not reviewed: `bbbbbbb`: merges main, `ccccccc`")
1 commit~a report on a commit the PR doesn't have~say("R2-D at ddddddd: none")
1 heading heading~a lens that gives a verdict, and a check that gives a count~say("R2-D at bbbbbbb: must-fix") | say("R2-S at bbbbbbb: 1 finding")
1 heading~a check that says must-fix, and no row of it blocks~finds(["R2-D1 | | | | no"]) | check("must-fix"; ["R2-D1 | | | | – "])
1 heading~a check's row with a pipe too many~finds(["R2-D1 | | | | no | a"])
0~a finding the check says doesn't block~finds(["**R2-D1** | – | `sev:dev` | `reach:normal` | no"])
1 report report~a finding no check has read~unsay("R2-D") | finds(["R2-D1 | | | | "]) | unsay("R2-S") | say("R2-B at bbbbbbb: 1 finding\n\n- **R1-D1** | x") | row("R1-D1 | x | fixed")
1 report~a finding reported after the check~finds(["R2-D1 | | | | "]) | say("R2-B at bbbbbbb: 1 finding\n\n- **R2-B1** | x") | row("R2-B1 | x | filed #9")
1 commit~a check on another commit than its round's reports~finds(["R2-D1 | | | | "]) | (.comments[-1].body) |= sub("bbbbbbb"; "aaaaaaa")
1 must-fix~a must-fix under a heading that says pass, and its row again with no~finds(["R2-D1 | | | | no"]) | check("pass"; ["R2-D1 | | | | yes", "R2-D1 | | | | no"])
1 must-fix~an earlier must-fix that still stands, under its own ID~check("must-fix"; ["R1-B1 | | | | yes"])
1 must-fix~an earlier must-fix nobody says is dealt with~unsay("R2-B") | say("R2-B at bbbbbbb: none") | say("R3-B at bbbbbbb: none\n\n- **R1-B1** | dealt with | x") | desc("Rounds: 2"; "Rounds: 3 (R3 void)")
0~an earlier must-fix that stands, and the next round's check lets it by~unsay("R2-B") | say("R2-B at bbbbbbb: 1 finding\n\n- **R1-B1** | x") | check("file"; ["R1-B1 | | | | no"])
0~a must-fix its own lens re-checked on the same commit~say("R2-R at bbbbbbb: 2 findings\n\n- **R1-R1** | x\n- **R2-R1** | y") | check("must-fix"; ["R1-R1 | | | | yes", "R2-R1 | | | | no"]) | say("R2-R at bbbbbbb: 1 finding\n\n- **R1-R1** | x") | say("R2-R at bbbbbbb: none\n\n- **R1-R1** | dealt with | x") | row("R1-R1 | x | fixed") | row("R2-R1 | y | filed #9")
1 must-fix~a must-fix its own lens re-checked, and it still stands~finds(["R2-D1 | | | | yes"]) | say("R2-D at bbbbbbb: none\n\n- **R2-D1** | dealt with | x") | say("R2-D at bbbbbbb: 1 finding\n\n- **R2-D1** | x\n- **R2-D1** | dealt with | y")
1 must-fix~a must-fix the check takes back, and its own lens hasn't re-checked~finds(["R2-D1 | | | | yes"]) | check("pass"; ["R2-D1 | | | | no"]) | say("R2-B at bbbbbbb: none\n\n- **R2-D1** | dealt with | x")
0~one seen outside a review, which behaviour re-checked~say("R1-S at aaaaaaa: must-fix\n\n| R1-X1 | | | | yes | x |") | row("R1-X1 | x | fixed") | say("R2-B at bbbbbbb: none\n\n- **R1-X1** | dealt with | x")
1 must-fix~one seen outside a review, which nobody re-checked~check("must-fix"; ["R2-X1 | | | | yes"]) | row("R2-X1 | x | owner's call: https://x.y/z")
1 ledger ledger ledger~a row in no end state~row("R1-D1 | x | open: fixed in aaaaaaa") | row("R1-D2 | x | filed") | row("R1-D3 | x | same as before")
1 ledger ledger ledger~an owner's call or a decision with no link, or an empty one~row("R1-D1 | x | owner's call: asked") | row("R1-D2 | x | decided") | row("R1-D3 | x | decided: [ADR 12]()")
1 ledger ledger~a row with two IDs, and one with a pipe too many~row("R1-D1/D2 | x | fixed") | row("R1-D3 | a | fixed | open")
0~every other end state~row("R1-D1 | x | same as R1-B1") | row("R1-D2 | x | filed #9") | row("R1-D3 | x | owner’s call (https://x.y/z)") | row("R1-D4 | x | shown wrong") | row("R1-D5 | x | decided: [ADR 12](ARCHITECTURE.md)") | row("R1-D6 | x | contrived") | row("R1-D7 | x | owner's call: https://x.y/z")
1 report ledger~a report that found something, with no ID and no row~say("R2-D at bbbbbbb: 1 finding")
1 ledger ledger ledger~a new and two earlier findings of a report and one of the check alone, and a row for one~say("R2-D at bbbbbbb: 2 findings\n\n- **R2-D1** | x\n- **R1-D1** | y\n- **R1-D2** | dealt with | z") | row("R1-D1 | y | filed #9") | check("file"; ["R2-D1 | | | | ", "R1-D1 | | | | ", "R2-T1 | | | | "])
1 ledger~two ledgers~say("## Finding ledger")
1 ledger ledger~no ledger~unsay("## Finding ledger")
1 size~a count that isn't GitHub's~.additions = 79
1 size~a deleted count that isn't GitHub's~.deletions = 6
1 size~no Size line~desc("Size:"; "Lines:")
1 size~no estimate~desc("estimated ~20–40 (±10) lines"; "small")
0~an estimate nobody agreed to~desc("estimated ~20–40 (±10) lines"; "none agreed") | grown("")
1 size~over twice the estimate~grown("")
0~over twice, with a link to the owner's answer~grown("; owner: <https://github.com/o/r/pull/7#issuecomment-1>")
0~over twice, with a Markdown link that wraps~grown("; owner: [their\r\n#7 answer](https://github.com/o/r/pull/7)")
1 size~over twice, with a quote and no link~grown("; owner: \"yes\"")
0~over twice, with CONTRIBUTING's ending for must-fixes, wrapped~grown($ending | sub("only, "; "only,\r\n"))
1 size~over twice, with half the ending~grown("; must-fixes only")
1 size~over twice, without saying that must-fixes caused it~grown("; nothing user-visible, no new field")
1 test test~a Rust and a bun test deleted, and Verification silent~went([]) | .was = {"a.rs": "#[ignore] #[tokio::test(x)]\n#[should_panic]\npub(crate) async fn a() {}\n", "b.test.tsx": "it.each<[n]>([\n  x,\n])(\n  \"b: c\", f)"} | .now = {"c.rs": "fn a() {}\n#[test]\nfn y() {}\n#[test]\nfn z() {}"} | desc("- Rounds"; "- Deleted `a`: gone, agent: why\r\n- Rounds")
1 test~a test after one that can't be read~went([]) | .was = {"b.test.ts": "test.each(x)( // c\n  'a', f)\n  test('b', f)\ntest.each(x)('c', f)"} | .now = {"b.test.ts": "test.each(x)( // c\n  'a', f)\ntest.each(x)('c', f)"}
0~a test moved to another file, and one within its file~.was = {"a.rs": "#[test]\nfn a() {}", "b.test.ts": "test.each(x)( // c\n  'a', f)\ntest.each(x)('c', f)"} | .now = {"b.rs": "  #[test]\n  /* a\n  fn zz */\n  fn a() {}", "b.test.ts": "test.each(x)('c', f)\ntest.each(x)( // c\n  'a', f)"}
1 test~one of two tests of the same name deleted~went(["a", "a"]) | .now = {"b.rs": "#[test]\nfn a() {}"}
0~deleted tests, each with an answer~went(["a", "b", "c", "e", "f"]) | .now = {"s/b.rs": "#[test]\nfn d() {}"} | says("- Deleted `a`, `e`: held by\r\n  `d`, not `zz`\r\n- Deleted `b`: gone, owner: <https://x.y/z>\r\n- Deleted `c`: gone, agent: `C` went\r\n- Deleted `f`: held by `s/b.rs`")
1 test~a deleted test held by one that isn't there~went(["a"]) | says("- Deleted `a`: held by `d`")
1 test test test~a behaviour gone, and nobody named or linked, or no why~went(["a", "b", "c"]) | says("- Deleted `a`: gone\r\n- Deleted `b`: gone, owner: yes\r\n- Deleted `c`: gone, agent:\r\n\r\nwhy")
1 test test test~an answer outside a list, one outside Verification, and one for a longer name~went(["a", "b", "c"]) | says("Deleted `a`: gone, agent: why\r\n\r\n- Deleted `cc`: gone, agent: like `c`") | desc("- Rounds"; "- Deleted `b`: gone, agent: why\r\n- Rounds")
1 report~no tests review of a deleted test~went(["a"]) | unsay("R2-T") | says("- Deleted `a`: gone, agent: why")
2~a base git can't get is an error, not a pass~.baseRefOid = "gone"
2~a git that is killed is an error, not a deleted test~push("d")
2~a file git can't read is an error, not a pass~.was = {"lost.rs": "#[test]\nfn a() {}"}
CASES
# What the gate checks is written only in its header, so the kinds there, in its
# code and in what the cases printed are the same.
words() { sort -u | paste -sd' ' -; }
kinds=$(sed -n 's/^#   - \([a-z-]*\): .*/\1/p' "$repo/scripts/merge-gate.sh" | words)
expect "merge gate: its header has every kind its code prints" "$(sed -n 's/.*problem("\([^"]*\).*/\1/p' "$repo/scripts/merge-gate.sh" | words)" "$kinds"
expect "merge gate: a case prints every kind in its header" "$kinds" "$(grep -o '[a-z-]*' <<<"$printed" | words)"
rm "$dir/fake-gate/pr"
expect "merge gate: GitHub out of reach is an error, not blocked" 2 \
    "$(PATH="$dir/fake-gate:$PATH" "$repo/scripts/merge-gate.sh" 7 >/dev/null 2>&1; echo $?)"
printf '#!/bin/sh\necho git version 2.28.1\n' >"$dir/fake-gate/git"
expect "merge gate: a git older than it needs is refused" 2 "$(gate .)"

# A CI job blocks a merge only when ci.yml's check job needs it (#539). A job
# with no timeout waits six hours on a stalled step. A workflow_run on a name no
# workflow has starts nothing and says nothing.
if python3 -c 'import yaml' 2>/dev/null; then
    python=(python3)
elif command -v uv >/dev/null; then
    python=(uv run -q --with pyyaml python)
else
    echo "checking the workflows needs python3 with PyYAML, or uv: install one" >&2
    exit 1
fi
"${python[@]}" -c '
import sys, yaml
flows = {path.rsplit("/", 1)[1]: yaml.safe_load(open(path, encoding="utf-8")) for path in sys.argv[1:]}
jobs = flows["ci.yml"]["jobs"]
names = {flow["name"] for flow in flows.values()}
# YAML reads the key "on" as true.
started = {name for flow in flows.values() if "workflow_run" in flow[True] for name in flow[True]["workflow_run"]["workflows"]}
bad = 0
for name, wrong in {
    "the check job of ci.yml needs every other job": set(jobs["check"]["needs"]) ^ (jobs.keys() - {"check"}),
    "every job on a runner has a timeout": {f"{file}: {job}" for file, flow in flows.items()
        for job, does in flow["jobs"].items() if "runs-on" in does and "timeout-minutes" not in does},
    "every workflow_run names a workflow there is": started - names,
}.items():
    print(f"FAIL {name}: {sorted(wrong)}" if wrong else f"ok   {name}")
    bad |= bool(wrong)
sys.exit(bad)
' "$repo"/.github/workflows/*.yml || fails=1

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
