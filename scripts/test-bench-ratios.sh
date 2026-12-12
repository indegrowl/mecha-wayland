#!/usr/bin/env bash
# Checks scripts/bench-ratios.py against a small criterion-shaped fixture.
set -euo pipefail
cd "$(dirname "$0")/.."

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

est() { mkdir -p "$(dirname "$1")"; printf '{"mean":{"point_estimate":%s}}\n' "$2" > "$1"; }
est "$dir/app/new/old/estimates.json" 200.0
est "$dir/app/new/new/estimates.json" 100.0
est "$dir/only/new/new/estimates.json" 5.0

out=$(python3 scripts/bench-ratios.py "$dir")
fail=0
grep -Eq '^app/new .*0\.500' <<<"$out" || { echo "missing: app/new ratio 0.500"; fail=1; }
grep -Eq '^only/new .*missing old' <<<"$out" || { echo "missing: only/new 'missing old'"; fail=1; }
if [ "$fail" -ne 0 ]; then
    echo "--- output was:"; echo "$out"; exit 1
fi
echo "bench-ratios: ok"
