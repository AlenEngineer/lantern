#!/usr/bin/env bash
# Reports whether a five-whys pass (/root-causes) is ok, due, or overdue over
# open `needs-5whys` findings (CONTRIBUTING.md, "Findings and root causes").
#
# Signals (computed from `gh issue list --label needs-5whys` and `scripts/labels.sh`):
#   - score:   sum(sev_points * reach_weight); due >= 20, overdue >= 30
#              (worst sev = N .. least = 1; reach:normal = 2, unusual = 1, contrived = 0)
#   - cluster: max open findings in one area:; due >= 4, overdue >= 6
#   - age:     oldest open finding with one of the two worst severities;
#              due >= 7 days, overdue >= 14 days
#   - count:   total open needs-5whys backstop; due >= 20, overdue >= 30
#
# Exit status: 0 = ok, 1 = due or overdue, 2 = error.
set -euo pipefail

repo_root=$(git rev-parse --show-toplevel 2>/dev/null || pwd)
labels_file="$repo_root/scripts/labels.sh"
if [[ ! -f $labels_file ]]; then
    echo "five-whys-check: missing $labels_file" >&2
    exit 2
fi

issues_json=$(gh issue list --label needs-5whys --state open -L 500 \
    --json number,labels,createdAt) || {
    echo "five-whys-check: failed to query GitHub issues" >&2
    exit 2
}

python3 - "$labels_file" "$issues_json" <<'PY'
import datetime as dt
import json
import re
import sys

labels_path, raw_issues = sys.argv[1], sys.argv[2]

# Severity order (worst first) from scripts/labels.sh
sevs = []
with open(labels_path, encoding="utf-8") as fh:
    for line in fh:
        m = re.match(r"^(sev:[a-z0-9-]+)\|", line.strip())
        if m and m.group(1) not in sevs:
            sevs.append(m.group(1))

if not sevs:
    print("five-whys-check: no sev: labels found in scripts/labels.sh", file=sys.stderr)
    sys.exit(2)

n_sevs = len(sevs)
sev_points = {name: n_sevs - idx for idx, name in enumerate(sevs)}
high_sevs = set(sevs[:2]) if n_sevs >= 2 else set(sevs)
reach_weights = {"reach:normal": 2, "reach:unusual": 1, "reach:contrived": 0}

issues = json.loads(raw_issues)
now = dt.datetime.now(dt.timezone.utc)

score = 0
areas = {}
oldest_high_days = None

for issue in issues:
    names = [lbl["name"] for lbl in issue.get("labels", [])]
    pts = next((sev_points[n] for n in names if n in sev_points), 1)
    wt = next((reach_weights[n] for n in names if n in reach_weights), 1)
    score += pts * wt

    for n in names:
        if n.startswith("area:"):
            areas[n] = areas.get(n, 0) + 1

    if any(n in high_sevs for n in names):
        created = dt.datetime.fromisoformat(issue["createdAt"].replace("Z", "+00:00"))
        age_days = max(0, (now - created).days)
        if oldest_high_days is None or age_days > oldest_high_days:
            oldest_high_days = age_days

count = len(issues)
max_area_name, max_area_count = ("none", 0)
if areas:
    max_area_name, max_area_count = max(areas.items(), key=lambda kv: (kv[1], kv[0]))

due_reasons = []
overdue_reasons = []

def check(val, due_at, over_at, label):
    if val >= over_at:
        overdue_reasons.append(f"{label} {val} (>={over_at})")
    elif val >= due_at:
        due_reasons.append(f"{label} {val} (>={due_at})")

check(score, 20, 30, "score")
check(max_area_count, 4, 6, f"area {max_area_name}")
if oldest_high_days is not None:
    check(oldest_high_days, 7, 14, "oldest high/mid age(d)")
check(count, 20, 30, "count")

age_str = f"{oldest_high_days}d" if oldest_high_days is not None else "n/a"
summary = (
    f"score {score}/20, max area {max_area_count}/4 ({max_area_name}), "
    f"oldest high/mid {age_str}/7d, count {count}/20"
)

if overdue_reasons:
    print(f"overdue | {summary} | triggers: {', '.join(overdue_reasons + due_reasons)}")
    sys.exit(1)
if due_reasons:
    print(f"due | {summary} | triggers: {', '.join(due_reasons)}")
    sys.exit(1)
print(f"ok | {summary}")
sys.exit(0)
PY
