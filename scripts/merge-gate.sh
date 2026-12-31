#!/usr/bin/env bash
# Checks that a PR's reviews, ledger and Size line meet CONTRIBUTING.md's merge step, just before
# `gh pr merge` (the `ship` skill, section 5). It reads the PR from GitHub and changes nothing.
# Each line it prints is one thing in the way, starting with its kind:
#
#   - heading:  a review report whose first line isn't `R<n>-<CODE> at <sha>: pass | file | must-fix`
#   - report:   a round without the report of a lens. Behaviour (B) and design (D) report in every
#               round, any other lens in every round from its first. The last round also needs tests
#               (T) when a test file changed, contract (C) when the PR closes an issue, and each of
#               Tests, Resilience and Contract that has a line in the description's Reviews.
#               Rounds the Rounds line calls void ("3 (R2 void)") are left out
#   - commit:   reports of one round on different commits, or on one that isn't the PR's; or a
#               commit after the last round that the Not reviewed line doesn't list with its reason
#   - must-fix: a lens whose last report found one. A later round re-checks it, or, when only the
#               description was wrong, a second report by that lens on the same commit
#   - ledger:   no `Finding ledger` comment, or more than one; a row still open, or in no state the
#               merge step names; a report that found something with no row
#   - size:     a Size line that isn't "estimated <L–H> lines; now +<A> −<D>" (or "none agreed; now
#               ..."), or whose count isn't GitHub's; or more added lines than twice H (without its
#               ±), with neither "owner: <link or quote>" nor "nothing user-visible, no new field"
#
# It can't judge whether the resilience review, or tests beside the code they test, should have
# run, nor whether what the PR says is true. Only the comments of people with write access count.
#
#   scripts/merge-gate.sh <PR>
#
# Exit status: 0 = nothing in the way, 1 = blocked, 2 = error. Needs gh and python3.
set -euo pipefail

if [[ $# -ne 1 || ! $1 =~ ^[0-9]+$ ]]; then
    echo "usage: $0 <PR number>" >&2
    exit 2
fi

fields=body,additions,deletions,changedFiles,headRefOid,commits,comments,files,closingIssuesReferences
pr_json=$(gh pr view "$1" --json "$fields") || {
    echo "merge-gate: failed to read PR #$1 from GitHub" >&2
    exit 2
}

# The PR goes in on descriptor 3: its comments are too long for an argument.
status=0
python3 - "$1" 3<<<"$pr_json" <<'PY' || status=$?
import json
import re
import sys

with open(3, encoding="utf-8") as fh:
    pr = json.load(fh)
problems = []


def problem(kind, text):
    problems.append(f"{kind}: {text}")


def plain(text):
    return re.sub(r"<!--.*?-->", "", text.replace("\r\n", "\n"), flags=re.S)


body = plain(pr["body"])
section = re.search(r"^## Reviews[ \t]*$(.*?)(?=^## |\Z)", body, re.M | re.S)
reviews = section[1] if section else ""


def line(name):
    """What the Reviews section says on its "- <name>:" line, with the lines wrapped under it."""
    found = re.search(rf"^- {name}:(.*?)(?=^- |^\s*$|\Z)", reviews, re.M | re.S)
    return found[1].strip() if found else ""


comments = [plain(c["body"]).strip() for c in pr["comments"]
            if c["authorAssociation"] in ("OWNER", "MEMBER", "COLLABORATOR")]
commits = [c["oid"] for c in pr["commits"]]
head = pr["headRefOid"]
if head not in commits:
    print(f"merge-gate: GitHub's list of {len(commits)} commits leaves out the head", file=sys.stderr)
    sys.exit(2)

# The reports: round -> lens -> [(commit, verdict)], oldest first.
rounds = {}
form = re.compile(r"[#* ]*R(\d+)-([A-Z]+) at `?([0-9a-f]{7,40})`?: \**(pass|file|must-fix)\b")
for comment in comments:
    first = comment.split("\n")[0]
    report = form.match(first)
    if report:
        n, code, sha, verdict = report.groups()
        rounds.setdefault(int(n), {}).setdefault(code, []).append((sha, verdict))
    elif re.match(r"\W*R\d+-[A-Z]+\b", first):
        problem("heading", f'"{first[:70]}" isn\'t R<n>-<CODE> at <sha>: pass | file | must-fix')

void = {int(n) for n in re.findall(r"\bR(\d+) void", line("Rounds"))}
counted = [n for n in range(1, max(rounds, default=0) + 1) if n not in void]
if not counted:
    problem("report", "no round of reviews is posted")

names = {"B": "behaviour", "D": "design", "T": "tests", "R": "resilience", "C": "contract"}
test_file = re.compile(r"(^|/)(tests?/|tests?\.rs$|test-[^/]*$)|\.test\.\w+$|^scripts/e2e/")
expected = {"B", "D"}
for n in range(1, max(rounds, default=0) + 1):
    reports = rounds.get(n, {})
    expected |= reports.keys()
    if n in void:
        continue
    if n == counted[-1]:
        # GitHub lists at most 100 files here; one it left out may be a test.
        if len(pr["files"]) < pr["changedFiles"] or any(test_file.search(f["path"]) for f in pr["files"]):
            expected.add("T")
        if pr["closingIssuesReferences"]:
            expected.add("C")
        expected |= {code for code in "TRC" if line(names[code].capitalize())}
    for code in sorted(expected - reports.keys()):
        problem("report", f"R{n} has no {names.get(code, 'lens ' + code)} report (R{n}-{code} at <sha>: ...)")

    reviewed = set()
    for code, posted in sorted(reports.items()):
        for sha, _ in posted:
            full = next((oid for oid in commits if oid.startswith(sha)), None)
            if full:
                reviewed.add(full)
            else:
                problem("commit", f"R{n}-{code} reviewed {sha}, which isn't a commit of the PR")
    if len(reviewed) > 1:
        problem("commit", f"R{n}'s reports are on different commits ({', '.join(sorted(o[:7] for o in reviewed))}): "
                          "a pushed fix takes a new round")
    if n == counted[-1] and reviewed:
        last = max(commits.index(oid) for oid in reviewed)
        for oid in commits[last + 1:]:
            if not re.search(rf"{oid[:7]}[0-9a-f]*\W+[^\W\d_]", line("Not reviewed")):
                problem("commit", f"{oid[:7]} came after R{n}: review it, or list it with why on the Not reviewed line")

for code in sorted({code for reports in rounds.values() for code in reports}):
    n = max(n for n, reports in rounds.items() if code in reports)
    if rounds[n][code][-1][1] == "must-fix":
        problem("must-fix", f"R{n}-{code} found one that {names.get(code, 'its lens')} hasn't re-checked")

# The ledger: one comment, a row per finding, each ended.
ledgers = [c for c in comments if re.match(r"\W*finding ledger\b", c, re.I)]
found = {f"R{n}-{code}" for n, reports in rounds.items() for code, posted in reports.items()
         if any(verdict != "pass" for _, verdict in posted)}
if len(ledgers) > 1 or (found and not ledgers):
    problem("ledger", f"{len(ledgers)} comments are headed Finding ledger, not one")
ended = re.compile(r"\W*(fixed\b|shown wrong\b|owner['’]s call\b|filed #\d|decided\b|contrived\b|same as \W*R\d)", re.I)
listed = set()
for row in re.findall(r"^[ \t]*\|(.+)\|[ \t]*$", "\n".join(ledgers), re.M):
    cells = [cell.strip() for cell in re.split(r"(?<!\\)\|", row)]
    if cells[0] == "ID" or not cells[0].strip(":- "):
        continue
    listed |= set(re.findall(r"R\d+-[A-Z]+(?=\d)", cells[0]))
    if not ended.match(cells[-1]):
        problem("ledger", f'{cells[0]} is "{cells[-1]}", not an end state')
for report in sorted(found - listed):
    problem("ledger", f"{report} found something, and no row has its ID")

# The Size line.
size = re.search(r"^[*_ ]*Size:(.*?)(?=^\s*$|^[-#]|\Z)", body, re.M | re.S)
count = size and re.search(r"\+([\d,]+)\s*[−–-]\s*([\d,]+)", size[1])
if not count:
    problem("size", 'no "Size: estimated <L–H> lines; now +<A> −<D>" line')
else:
    added, deleted = (int(number.replace(",", "")) for number in count.groups())
    if (added, deleted) != (pr["additions"], pr["deletions"]):
        problem("size", f"it says +{added} −{deleted}, and GitHub +{pr['additions']} −{pr['deletions']}")
    before, after = size[1][:count.start()], size[1][count.end():]
    top = re.search(r"([\d,]*\d)\s*(?:\(?±\s*[\d,]+\)?)?\s*lines", before)
    settled = re.search(r"owner: *(\S*https?://|[\"“])|nothing user-visible, no new field", after, re.I)
    if not top and not re.search(r"\bnone\b.*\bagreed\b", before, re.I | re.S):
        problem("size", 'it has no estimate ("estimated <L–H> lines") and doesn\'t say none was agreed')
    elif top and pr["additions"] > 2 * int(top[1].replace(",", "")) and not settled:
        problem("size", f"{pr['additions']} added lines are over twice the estimate's {top[1]}: if the PR adds "
                        'something user-visible or a new field, ask the owner and add "owner: <link or quote>"; '
                        'if not, add "nothing user-visible, no new field"')

for text in problems:
    print(text)
if problems:
    print(f"#{sys.argv[1]} is blocked: {len(problems)} in the way (CONTRIBUTING.md, \"Merge\")")
    sys.exit(3)
print(f"#{sys.argv[1]}: nothing in the way, R{counted[-1]} is the last round")
PY
# Python exits 1 on its own errors, so blocked comes out as 3.
case $status in
0) exit 0 ;;
3) exit 1 ;;
*) exit 2 ;;
esac
