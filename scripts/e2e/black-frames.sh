#!/usr/bin/env bash
# Says where the stage went black in a run grabbed with E2E_RECORD=1
# (scripts/e2e.sh writes <outdir>/frames): one line per stretch of grabs
# that are black, or the look's dark colour, all over (dark and flat: a
# slide of light words on black isn't counted), with when it began
# (in the app log's clock) and how long it lasted.
#
#   scripts/e2e/black-frames.sh <outdir>
#
# The stage is dark before its first step goes on and after the app quits:
# a stretch that starts with the first grab or lasts to the last is left
# out. Prints nothing when it never went black otherwise.
set -euo pipefail
out=${1:?usage: $0 <outdir>}
# The grabs are named by the wall clock, the app log counts from when the
# app started (scripts/e2e.sh notes it): within a few milliseconds.
began=$(cat "$out/started")
bash -c 'for frame in "$1"/*.jpg; do
    printf "%s %s\n" "$(basename "$frame" .jpg)" \
        "$(magick "$frame" -colorspace gray -format "%[fx:mean] %[fx:standard_deviation]" info:)"
done' frames "$out/frames" |
    awk -v began="$began" '
        { t = $1 - began; dark = ($2 < 0.1 && $3 < 0.01) }
        NR == 1 { first = 1 }
        dark && !inside { inside = 1; from = t; leading = first }
        !dark && inside {
            inside = 0
            if (!leading) printf "black at %.2f s for %.0f ms\n", from, (t - from) * 1000
        }
        { first = 0 }'
