#!/usr/bin/env python3
"""Print new/old ratios from a criterion output directory.

    bench-ratios.py CRITERION_DIR

Both runs are saved as named criterion baselines: `old` (the old app) and
`kernel`. Every benchmark directory holding old/estimates.json or
kernel/estimates.json becomes one row: id, old and new (kernel) mean time,
and new/old. A side that is missing is shown, never dropped. Criterion's own
new/ directory is never read: it holds whichever run touched the benchmark
last, so the old run leaves a stale copy there.
"""
import json
import os
import sys


def mean_ns(path):
    with open(path) as f:
        return json.load(f)["mean"]["point_estimate"]


def fmt_ns(ns):
    for unit, scale in (("s", 1e9), ("ms", 1e6), ("µs", 1e3), ("ns", 1.0)):
        if ns >= scale:
            return f"{ns / scale:.3f} {unit}"
    return f"{ns * 1e3:.3f} ps"


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__.strip())
    root = sys.argv[1]
    rows = []
    for dirpath, dirnames, _ in os.walk(root):
        sides = {}
        for side, dirname in (("old", "old"), ("new", "kernel")):
            est = os.path.join(dirpath, dirname, "estimates.json")
            if os.path.isfile(est):
                sides[side] = mean_ns(est)
        if sides:
            bench_id = os.path.relpath(dirpath, root)
            rows.append((bench_id, sides.get("old"), sides.get("new")))
            dirnames.clear()
    rows.sort()

    table = [("id", "old", "new", "new/old")]
    for bench_id, old, new in rows:
        if old is None:
            ratio = "missing old"
        elif new is None:
            ratio = "missing new"
        else:
            ratio = f"{new / old:.3f}"
        table.append((
            bench_id,
            fmt_ns(old) if old is not None else "-",
            fmt_ns(new) if new is not None else "-",
            ratio,
        ))
    widths = [max(len(r[i]) for r in table) for i in range(4)]
    for r in table:
        print("  ".join(c.ljust(w) for c, w in zip(r, widths)).rstrip())


if __name__ == "__main__":
    main()
