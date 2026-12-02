#!/usr/bin/env python3
"""Print the first failing step of a gate cell, Java beside Rust, cut to a readable width.

    gate_fail.py D:/ffb_scratch/gate/human_vs_human_bb2020_1.0/gate.log [seed]

The gate log holds one very long `PARITY FAIL seed=N ... java=Some(..) rust=Some(..)` line per
failing seed; this splits it and shows the fields that differ.
"""
import io
import re
import sys

FIELDS = ["i", "turn", "half", "active", "dialog", "state_hash", "actions", "chosen", "dice", "post_hash"]


def fields(rec):
    out = {}
    for f in FIELDS:
        m = re.search(r"\b%s: (\"[^\"]*\"|\[[^\]]*\]|[^,}]+)" % f, rec)
        out[f] = m.group(1) if m else "?"
    return out


def main():
    path = sys.argv[1]
    want = sys.argv[2] if len(sys.argv) > 2 else None
    lines = io.open(path, encoding="utf-8", errors="replace").read().split("\n")
    fails = [l for l in lines if "PARITY FAIL seed=" in l]
    print("%d failing seeds: %s" % (len(fails), " ".join(re.findall(r"seed=(\d+)", " ".join(f[:40] for f in fails)))))
    for l in fails:
        seed = re.search(r"seed=(\d+)", l).group(1)
        if want and seed != want:
            continue
        head = l.split(" java=", 1)[0]
        rest = l.split(" java=", 1)[1] if " java=" in l else ""
        j, r = (rest.split(" rust=", 1) + [""])[:2]
        fj, fr = fields(j), fields(r)
        print(head.strip())
        for f in FIELDS:
            mark = " " if fj[f] == fr[f] else "*"
            print("  %s %-10s java=%s" % (mark, f, fj[f][:150]))
            if fj[f] != fr[f]:
                print("    %-10s rust=%s" % ("", fr[f][:150]))
        if not want:
            break
    return 0


if __name__ == "__main__":
    sys.exit(main())
