"""The LaTeX body of the paper's table: decisions by type in the training and test sets with the
final model's top-1 accuracy, and the share of each type in games the model plays against itself.

    python paper/table_tex.py <policy log dir> [<policy log dir> ...]

One model-v-model column per log dir (e.g. games played with the most probable action, and games
sampled from the policy). Needs paper/eval_types.json (eval_types.py). Writes paper/table_body.tex.
"""
import collections
import glob
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from decision_table import ROWS, match  # noqa: E402


def played(folder):
    """(kind, type) -> decisions the model took in the games logged in `folder`, and the games."""
    model, games = collections.Counter(), set()
    for f in glob.glob(os.path.join(folder, "*.policy.*.jsonl")):
        games.add(os.path.basename(f).split(".policy.")[0])
        for line in open(f):
            r = json.loads(line)
            t = r["chosen"].get("type")
            # a decision with one legal option is no decision; the human sets do not hold them either
            if r["k"] != "setup" and t and r.get("n_legal") != 1:
                model[(r["k"], t)] += 1
    return model, len(games)


ev = json.load(open(os.path.join(HERE, "eval_types.json")))
runs = [played(d) for d in sys.argv[1:]]
tr = {(r["group"], r["row"]): r for r in ev["train"]["rows"]}
te = {(r["group"], r["row"]): r for r in ev["test"]["rows"]}
nt, ne = ev["train"]["n"], ev["test"]["n"]
pct = lambda x: "--" if x is None else f"{100 * x:.1f}\\%"
share = lambda n, total: f"{100 * n / total:.2f}\\%"
cols = 7 + len(runs)
lines, group = [], None
for g, name, kind, types in ROWS:
    if g != group:
        lines.append(f"\\multicolumn{{{cols}}}{{@{{}}l}}{{\\emph{{{g}}}}} \\\\")
        group = g
    a, b = tr[(g, name)], te[(g, name)]
    cells = [f"\\quad {name}", f"{a['n']:,}", pct(a["acc"]), share(a["n"], nt), f"{b['n']:,}", pct(b["acc"]), share(b["n"], ne)]
    for model, _ in runs:
        m = sum(v for (k, t), v in model.items() if match(k, t, kind, types))
        cells.append(share(m, sum(model.values())))
    lines.append(" & ".join(cells) + " \\\\")
lines.append("\\midrule")
lines.append(" & ".join(["All", f"{nt:,}", pct(ev["train"]["acc"]), "", f"{ne:,}", pct(ev["test"]["acc"]), ""]
                        + [f"{sum(m.values()):,}" for m, _ in runs]) + " \\\\")
open(os.path.join(HERE, "table_body.tex"), "w", encoding="utf-8", newline="\n").write("\n".join(lines) + "\n")
print("\n".join(lines))
print("games", [g for _, g in runs], "train nll %.3f test nll %.3f" % (ev["train"]["nll"], ev["test"]["nll"]))
