#!/usr/bin/env bash
# Checks a PR just before `gh pr merge` against part of CONTRIBUTING.md's merge step, which says
# which PRs this is for. It changes nothing on GitHub, and in the clone only adds the commits
# of the PR and its base, with no ref and no `FETCH_HEAD`. What it checks is written only here. Each
# line it prints is one thing in the way, starting with its kind:
#
#   - heading:  a report that starts with its `R<n>-<CODE>`, but not in the form the `ship` skill
#               gives a lens or the check (`R<n>-S`); or a check's row that starts with an ID and
#               isn't six cells; or a check that says must-fix, and no row of it blocks
#   - report:   a finding of a round that no `R<n>-S` of the round has a row for; or a round without
#               the report of a lens. CONTRIBUTING's step 6 says which lens runs
#               when, and this checks the part of it that shows: behaviour (B) and design (D) in
#               every round, any other lens in every round from its first. The last round also
#               needs tests (T) when a file step 6 names for it changed, a test is deleted (as "test"
#               below finds it), or GitHub's list of files is cut short, contract (C) when the PR
#               closes an issue, and each of Tests, Resilience and Contract that has a line in the
#               description's Reviews.
#               Rounds the Rounds line calls void ("3 (R2 void)") are left out
#   - commit:   reports of one round on different commits, or on one that isn't the PR's; or a
#               commit after the last round that the Not reviewed line doesn't list with its reason
#   - must-fix: a finding that a round's check says blocks, until the reviewer who re-checks it says
#               in a later report that it is `dealt with`, or a later round's check says that it
#               doesn't block. That reviewer is the lens its ID names, or behaviour for one seen
#               outside a review (`X`), and the report is of a later round, or of the same one when
#               the finding needed no commit (CONTRIBUTING's Rounds)
#   - ledger:   a finding of any report with no row; a row not in the `ship` skill's form, or whose
#               state isn't an end the merge step names, with a link for `owner's call` and
#               `decided`; more than one `Finding ledger` comment, or none when a report found
#               something
#   - size:     a Size line in none of the forms CONTRIBUTING's Order step gives, or whose count
#               isn't GitHub's; or more added lines than twice the estimate, without one of the
#               endings Order asks for then
#   - test:     a test whose name the PR takes out and adds nowhere, with no item in Verification in
#               the form CONTRIBUTING's step 5 gives; or an item whose first test after "held by" is
#               neither named in a file of the PR's head nor a path there. It sees a Rust function
#               under an attribute named `test`, and in `*.test.*` files a call of `test` or `it`
#               with its title in quotes. The call starts its line, and so does the attribute, but
#               for other attributes
#
# Everything else the merge step asks for stays with whoever merges. So does what these checks
# can't see:
#
#   - a lens that should have run, when nothing above shows it: a test added or changed inside a
#     source file, say
#   - a report that doesn't start with its `R<n>-<CODE>`, or its findings
#   - a finding not in the `ship` skill's form (with no ID, say), under `none` or beside one that is
#   - whether the check's labels, and what it says blocks, are right
#   - who wrote a report: any comment by someone with write access counts
#   - whether a must-fix re-checked on the same commit is one that needed no commit
#   - whether a row, a link, an estimate, an ending or a commit's reason is true
#   - a deleted test of another kind: a case in `scripts/test-release.sh`, a script in `scripts/e2e/`,
#     a doc example, a test a macro writes, or a row of a table one test goes through
#   - a deleted test in a shape "test" above doesn't give: under `#[rstest]` or `#[cfg_attr(.., test)]`;
#     after other code on its line; `test` imported by another name; a `test.each` table in backticks;
#     a comment before the title, or a title in a variable
#   - a test that keeps its name and checks less, or is skipped
#   - whether the test an item names holds the behaviour, or who it says decided did
#   - growth to twice the estimate or a little under
#
#   scripts/merge-gate.sh <PR>
#
# Exit status: 0 = nothing in the way, 1 = blocked, 2 = error. Needs gh, python3, a full clone whose
# `origin` is the PR's repo, and git 2.29 or later, for `git fetch --no-write-fetch-head`.
if ! [[ $(git version) =~ ([0-9]+)\.([0-9]+) ]] || ((BASH_REMATCH[1] * 100 + BASH_REMATCH[2] < 229)); then
    echo "$0 needs git 2.29 or later; this is: $(git version)" >&2
    exit 2
fi
set -euo pipefail

if [[ $# -ne 1 || ! $1 =~ ^[0-9]+$ ]]; then
    echo "usage: $0 <PR number>" >&2
    exit 2
fi

fields=body,additions,deletions,changedFiles,baseRefOid,headRefOid,commits,comments,files,closingIssuesReferences
pr_json=$(gh pr view "$1" --json "$fields") || {
    echo "merge-gate: failed to read PR #$1 from GitHub" >&2
    exit 2
}

# The PR goes in on descriptor 3: its comments are too long for an argument.
status=0
python3 - "$1" 3<<<"$pr_json" <<'PY' || status=$?
import json
import os
import re
import subprocess
import sys
from collections import Counter

with open(3, encoding="utf-8") as fh:
    pr = json.load(fh)
problems = []


def problem(kind, text):
    problems.append(f"{kind}: {text}")


def plain(text):
    return re.sub(r"<!--.*?-->", "", text.replace("\r\n", "\n"), flags=re.S)


def section(name):
    found = re.search(rf"^## {name}[ \t]*$(.*?)(?=^## |\Z)", body, re.M | re.S)
    return found[1] if found else ""


def git(*args):
    """What git prints. Whatever keeps it from doing all it was asked ends the gate."""
    try:
        done = subprocess.run(["git", "-c", "maintenance.auto=false", *args], stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, encoding="utf-8", errors="replace", timeout=120,
                              env={**os.environ, "GIT_TERMINAL_PROMPT": "0"})
    except subprocess.TimeoutExpired:
        sys.exit(f"merge-gate: git {args[0]} took over two minutes")
    # grep exits 1 when nothing matches, and also after a file it couldn't read, which it names.
    nothing = args[0] == "grep" and done.returncode == 1
    if done.returncode and not nothing or args[0] == "grep" and done.stderr:
        hint = ": is this a full clone?" if args[0] == "merge-base" else ""
        sys.exit(f"{done.stderr}merge-gate: git {args[0]} failed{hint}")
    return done.stdout


body = plain(pr["body"])
reviews = section("Reviews")


def line(name):
    """What the Reviews section says on its "- <name>:" line, with the lines wrapped under it."""
    found = re.search(rf"^- {name}:(.*?)(?=^- |^\s*$|\Z)", reviews, re.M | re.S)
    return found[1].strip() if found else ""


def split_row(row):
    """A table row's cells. GitHub shows a row without its outer pipes too, so any line with a pipe is one."""
    return [cell.strip() for cell in re.split(r"(?<!\\)\|", re.sub(r"^\||(?<!\\)\|$", "", row.strip()))]


comments = [plain(c["body"]).strip() for c in pr["comments"]
            if c["authorAssociation"] in ("OWNER", "MEMBER", "COLLABORATOR")]
commits = [c["oid"] for c in pr["commits"]]
head = pr["headRefOid"]
if head not in commits:
    print(f"merge-gate: GitHub's list of {len(commits)} commits leaves out the head", file=sys.stderr)
    sys.exit(2)

# The deleted tests' names, from the whole files on each side, not from the diff: GitHub gives
# none for a PR of more than 300 files, the kind that deletes the most.
# For each language, what starts a test, and what stands between that and its name.
rust = (r"^[ \t]*(?:#\[.*\] *)?#\[(?:\w+::)*test(?:\(.*\))?[(\]]",
        r"(?:.*\n)*?[ \t]*(?:#\[.*\] *)?(?:\w+(?:\([^()]*\))? +)*fn (?P<name>\w+)\s*[(<]")
bun = (r"^[ \t]*(?:test|it)(?=[.(])",
       r"(?s)(?:\.\w+)*(?:\.\w+(?:<.*?>)?\(.*?\))?\(\s*(?P<quote>['\"`])(?P<name>(?:\\.|(?!(?P=quote)).)*)(?P=quote)")


def named(source, start, name):
    """The names of a source's tests. Each is looked for only from where its test starts to where the
    next one does, so a test that can't be read hides no other."""
    starts = list(re.finditer(start, source, re.M))
    ends = [following.start() for following in starts[1:]] + [len(source)]
    found = [re.compile(name).match(source, test.end(), end) for test, end in zip(starts, ends)]
    return [match["name"] for match in found if match]


def tests(commit):
    def text(files):
        return git("grep", "-hI", "--no-color", "--no-line-number", "--no-column", "", commit, "--", f":/{files}")
    return Counter(named(text("*.rs"), *rust) + named(text("*.test.*"), *bun))


git("fetch", "-q", "--no-tags", "--no-write-fetch-head", "origin", pr["baseRefOid"], head)
gone = tests(git("merge-base", pr["baseRefOid"], head).strip()) - tests(head)

# The reports: round -> code -> [(place among the comments, commit, findings)], oldest first. A lens's
# findings are those it lists, each with whether it stands. The check's (S), each with whether it blocks.
rounds = {}
ids = set()
form = re.compile(r"[#* ]*R(\d+)-([A-Z]+) at `?([0-9a-f]{7,40})`?: \**(none|\d+ findings?|pass|file|must-fix)\b")
for place, comment in enumerate(comments):
    first = comment.split("\n")[0]
    report = form.match(first)
    if report and (report[2] == "S") == (report[4] in ("pass", "file", "must-fix")):
        n, code, sha, verdict = report.groups()
        if code == "S":
            found = {}
            for row in comment.split("\n"):
                cells = split_row(row)
                finding = re.match(r"\W*(R\d+-[A-Z]+\d+)(\W*$)?", cells[0])
                if len(cells) == 1 or not finding:
                    continue
                if len(cells) != 6 or finding[2] is None:
                    problem("heading", f'"{row.strip()[:70]}" in R{n}-S isn\'t one ID and its five cells')
                    cells = [""] * 6
                # On two rows, it blocks if one says so.
                found[finding[1]] = found.get(finding[1]) or bool(re.match(r"\W*(?!no(?:ne)?\b)\w", cells[4], re.I))
            if verdict == "must-fix" and not any(found.values()):
                problem("heading", f"R{n}-S says must-fix, and no row of it blocks")
        else:
            # Each on its own line, whatever round first raised it. On two lines, it stands if one says so.
            listed = re.findall(r"^[-*] \W*(R\d+-[A-Z]+\d+)\W*\|\W*(dealt with\b)?", comment, re.M)
            found = {finding: (finding, "") in listed for finding, _ in listed}
            if verdict != "none" and not any(found.values()):
                found[f"R{n}-{code}"] = True
        ids |= found.keys()
        rounds.setdefault(int(n), {}).setdefault(code, []).append((place, sha, found))
    elif re.match(r"\W*R\d+-[A-Z]+\b", first):
        problem("heading", f'"{first[:70]}" isn\'t R<n>-<CODE> at <sha>: none | <k> findings, or '
                           "R<n>-S at <sha>: pass | file | must-fix")

void = {int(n) for n in re.findall(r"\bR(\d+) void", line("Rounds"))}
counted = [n for n in range(1, max(rounds, default=0) + 1) if n not in void]
if not counted:
    problem("report", "no round of reviews is posted")

names = {"B": "behaviour", "D": "design", "T": "tests", "R": "resilience", "C": "contract"}
test_file = re.compile(r"(^|/)(tests?/|tests?\.rs$|test-[^/]*$)|\.test\.\w+$|^scripts/(e2e/|(e2e|isolated)\.sh$)")
expected = {"B", "D"}
for n in range(1, max(rounds, default=0) + 1):
    reports = rounds.get(n, {})
    expected |= reports.keys() - {"S"}
    if n in void:
        continue
    if n == counted[-1]:
        # GitHub lists at most 100 files here; one it left out may be a test.
        if gone or len(pr["files"]) < pr["changedFiles"] or any(test_file.search(f["path"]) for f in pr["files"]):
            expected.add("T")
        if pr["closingIssuesReferences"]:
            expected.add("C")
        expected |= {code for code in "TRC" if line(names[code].capitalize())}
    for code in sorted(expected - reports.keys()):
        problem("report", f"R{n} has no {names.get(code, 'lens ' + code)} report (R{n}-{code} at <sha>: ...)")

    checked = {name for *_, rows in reports.get("S", []) for row in rows for name in (row, row.rstrip("0123456789"))}
    standing = {finding for code in reports.keys() - {"S"} for *_, found in reports[code]
                for finding, stands in found.items() if stands}
    for finding in sorted(standing - checked):
        problem("report", f"no check has a row for {finding} (R{n}-S at <sha>: ...)")

    reviewed = set()
    for code, posted in sorted(reports.items()):
        for _, sha, _ in posted:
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



def rechecker(finding):
    """The lens that re-checks a finding: the one its ID names, or behaviour for one seen outside a review."""
    code = finding.split("-")[1].rstrip("0123456789")
    return "B" if code == "X" else code


def ended(finding, since):
    """Whether the last its re-checker says of a finding, after the check at `since`, is `dealt with`."""
    said = [found[finding] for n in counted for place, _, found in rounds.get(n, {}).get(rechecker(finding), [])
            if place > since and finding in found]
    return said[-1:] == [False]


# What blocks: finding -> the place of the check that says so, in the last round whose check has a row for it.
blocking = {}
for n in counted:
    checks = [(finding, place, blocks) for place, _, found in rounds.get(n, {}).get("S", [])
              for finding, blocks in found.items()]
    for finding, *_ in checks:
        blocking.pop(finding, None)
    blocking.update({finding: place for finding, place, blocks in checks if blocks})
for finding, since in sorted(blocking.items()):
    if not ended(finding, since):
        lens = names.get(rechecker(finding), "lens " + rechecker(finding))
        problem("must-fix", f"{finding} blocks, and {lens} hasn't said since that it is dealt with")

# A link to the owner's answer or a decision: plain, or Markdown's, and not empty.
link = r"(?:<?https?://|\[[^\]]*\]\([^)\s])"

# The ledger: one comment, a row per finding, each ended.
ledgers = [c for c in comments if re.match(r"\W*finding ledger\b", c, re.I)]
if len(ledgers) > 1 or (ids and not ledgers):
    problem("ledger", f"{len(ledgers)} comments are headed Finding ledger, not one")
ended = re.compile(r"\W*(fixed\b|shown wrong\b|filed #\d|contrived\b|same as \W*R\d"
                   rf"|(owner['’]s call|decided)\b.*{link})", re.I)
listed = set()
for row in "\n".join(ledgers).split("\n"):
    cells = split_row(row)
    if len(cells) == 1 or cells[0] == "ID" or not cells[0].strip(":-"):
        continue
    finding = re.fullmatch(r"\W*((R\d+-[A-Z]+)\d+)\W*", cells[0])
    if not finding or len(cells) != 3:
        problem("ledger", f'"{row.strip()[:70]}" isn\'t one ID, its finding and its state')
        continue
    listed |= set(finding.groups())
    if not ended.match(cells[2]):
        problem("ledger", f'{finding[1]} is "{cells[2]}", not an end the merge step names, with its link')
for finding in sorted(ids - listed):
    problem("ledger", f"{finding} has no row")

# The Size line, up to a blank line, a list or a heading, as one line.
order = 'CONTRIBUTING.md, "How a change gets merged", step 1'
size = re.search(r"^[*_ ]*Size:(.*?)(?=^\s*$|^(?:[-*]|#+) |\Z)", body, re.M | re.S)
size = " ".join(size[1].split()) if size else ""
count = re.search(r"\+([\d,]+) ?[−–-] ?([\d,]+)", size)
if not count:
    problem("size", f"no Size line with the count, in the form of {order}")
else:
    added, deleted = (int(number.replace(",", "")) for number in count.groups())
    if (added, deleted) != (pr["additions"], pr["deletions"]):
        problem("size", f"it says +{added} −{deleted}, and GitHub +{pr['additions']} −{pr['deletions']}")
    before, after = size[:count.start()], size[count.end():]
    top = re.search(r"([\d,]*\d) ?(?:\(?± ?[\d,]+\)?)? ?lines", before)
    settled = re.search(rf"owner: ?{link}|must-fixes only, nothing user-visible, no new field", after, re.I)
    if not top and not re.search(r"\bnone\b.*\bagreed\b", before, re.I):
        problem("size", f"it has no estimate, and doesn't say that none was agreed ({order})")
    elif top and pr["additions"] > 2 * int(top[1].replace(",", "")) and not settled:
        problem("size", f"{pr['additions']} added lines are over twice the estimate's {top[1]}: ask the owner and "
                        f"link their answer. {order}, has the form, and the one case that needs no answer")

answered = ""
for item in re.findall(r"^- (Deleted `.*?)(?=^- |^\s*$|\Z)", section("Verification"), re.M | re.S):
    answer = re.fullmatch(rf"(.*?): (?:held by `(.+?)`.*|gone, (?:owner: ?{link}|agent: ?\S).*)", " ".join(item.split()))
    if answer:
        answered += answer[1]
        if answer[2] and not git("grep", "-lF", "-e", answer[2], head, "--", ":/") and (
                answer[2] not in git("ls-tree", "-rz", "--name-only", "--full-tree", head).split("\0")):
            problem("test", f"{answer[1]} is held by `{answer[2]}`, it says, and nothing at the head has that name")
for name in gone:
    if f"`{name}`" not in answered:
        problem("test", f"`{name}` is deleted or renamed, and Verification doesn't say what holds its behaviour now, or "
                        'who decided it is gone, in the form of CONTRIBUTING.md, "How a change gets merged", step 5')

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
