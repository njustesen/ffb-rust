#!/usr/bin/env python3
"""Count report kinds in a gate's report streams, Java and Rust side by side.

    report_counts.py DIR [SUBSTRING ...]

DIR is searched recursively for `seed_*_java_reports.jsonl` / `seed_*_rust_reports.jsonl`
(a gate folder under D:/ffb_scratch/gate/, or several cells' common parent). With SUBSTRINGs,
only report ids containing one of them (case-insensitive) are listed.

This is the "the mechanic fired, with equal counts" evidence the backlog asks for when a row
is closed by a parity gate: a green gate over games in which the step never ran proves nothing.
Exits 1 when a listed kind has different counts on the two sides.
"""
import collections
import io
import json
import os
import sys


def main():
    sys.stdout.reconfigure(errors="replace")
    root, wanted = sys.argv[1], [w.lower() for w in sys.argv[2:]]
    counts = {"java": collections.Counter(), "rust": collections.Counter()}
    games = {"java": 0, "rust": 0}
    for d, _dirs, files in os.walk(root):
        for name in files:
            for side in ("java", "rust"):
                if name.startswith("seed_") and name.endswith("_%s_reports.jsonl" % side):
                    games[side] += 1
                    with io.open(os.path.join(d, name), encoding="utf-8", errors="replace") as fh:
                        for line in fh:
                            line = line.strip()
                            if not line:
                                continue
                            try:
                                rid = json.loads(line).get("reportId")
                            except ValueError:
                                continue
                            if rid:
                                counts[side][rid] += 1
    kinds = sorted(set(counts["java"]) | set(counts["rust"]))
    if wanted:
        kinds = [k for k in kinds if any(w in k.lower() for w in wanted)]
    print("games: java %d, rust %d" % (games["java"], games["rust"]))
    rc = 0
    for k in kinds:
        j, r = counts["java"][k], counts["rust"][k]
        flag = "" if j == r else "   <-- DIFFERS"
        if j != r:
            rc = 1
        print("%8d %8d  %s%s" % (j, r, k, flag))
    if not kinds:
        print("(no report kind matches)")
    return rc


if __name__ == "__main__":
    sys.exit(main())
