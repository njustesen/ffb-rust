"""How often is a re-roll used, by the kind of roll: coaches (training set) against the model.

    python paper/reroll_stats.py <shards dir> <policy log dir> [<policy log dir> ...]

Coaches: every re-roll decision of the training split (the question the server asked after a
failed roll, or with the block dice on the table). Model: the same decisions in the policy logs
of games it played (serve.py --log-prefix). Prints a table and writes paper/reroll_stats.json
and the LaTeX rows paper/reroll_body.tex.
"""
from __future__ import annotations

import collections
import glob
import json
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.join(ROOT, "..", "setup_bc"))
from gfeatures import KINDS, N_ASK, N_GLOBALS, NS, ROLLS, roll_of  # noqa: E402

NAMES = {"block": "Block dice", "dodge": "Dodge", "rush": "Rush", "pick": "Pick-up", "catch": "Catch", "pass": "Pass",
         "other": "Other rolls"}


def main():
    shards, logs = sys.argv[1], sys.argv[2:]
    kind = KINDS.index("reroll")
    first = N_GLOBALS - N_ASK + 2                       # the one-hot of the roll inside the globals
    human = collections.Counter()
    for f in sorted(glob.glob(os.path.join(shards, "shard_*.npz"))):
        d = np.load(f)
        m = (d["split"] == 0) & (d["kind"] == kind)
        rolls = d["glob"][m][:, first:first + len(ROLLS)].argmax(1)
        used = d["label"][m] != NS["NO"]
        for r, u in zip(rolls, used):
            human[(ROLLS[r], bool(u))] += 1
    runs = []
    for folder in logs:
        c = collections.Counter()
        for f in glob.glob(os.path.join(folder, "*.policy.*.jsonl")):
            for line in open(f):
                r = json.loads(line)
                if r["k"] == "reroll":
                    c[(ROLLS[roll_of((r.get("x") or {}).get("action"))], r["chosen"].get("type") != "NO")] += 1
        runs.append(c)
    rows, tex = [], []
    for roll in ROLLS + ["all"]:
        def rate(c):
            yes = sum(v for (r, u), v in c.items() if u and roll in (r, "all"))
            n = sum(v for (r, _), v in c.items() if roll in (r, "all"))
            return n, (yes / n if n else None)
        h, ms = rate(human), [rate(c) for c in runs]
        rows.append({"roll": roll, "human_n": h[0], "human_used": h[1], "model": [{"n": n, "used": u} for n, u in ms]})
        pct = lambda x: "--" if x is None else f"{100 * x:.1f}\\%"   # noqa: E731
        name = "All" if roll == "all" else NAMES[roll]
        if roll == "all":
            tex.append("\\midrule")
        tex.append(" & ".join([name, f"{h[0]:,}", pct(h[1])] + [x for n, u in ms for x in (f"{n:,}", pct(u))]) + " \\\\")
        print(f"{name:12s} coaches {h[0]:7,d} used {'-' if h[1] is None else f'{100 * h[1]:5.1f}%'}   "
              + "   ".join(f"model {n:5,d} used {'-' if u is None else f'{100 * u:5.1f}%'}" for n, u in ms))
    with open(os.path.join(HERE, "reroll_stats.json"), "w") as f:
        json.dump({"rows": rows, "shards": shards, "logs": logs}, f, indent=1)
    with open(os.path.join(HERE, "reroll_body.tex"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(tex) + "\n")


if __name__ == "__main__":
    main()
