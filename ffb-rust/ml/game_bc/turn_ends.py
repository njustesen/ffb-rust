"""How do the model's turns end in games it plays against itself?

    python turn_ends.py <policy log dir> [...]

Both sides' policy logs of a game are merged by replay position; a run of decisions by one side is
a turn. Per folder: turns, activations per turn, and the last decision of each turn by type.
"""
import collections
import glob
import json
import os
import sys

for folder in sys.argv[1:]:
    games = collections.defaultdict(list)
    for f in glob.glob(os.path.join(folder, "*.policy.*.jsonl")):
        with open(f) as fh:
            games[os.path.basename(f).split(".policy.")[0]] += [json.loads(line) for line in fh]
    last, turns, acts = collections.Counter(), 0, 0
    for rows in games.values():
        rows = [d for d in rows if d["k"] not in ("setup", "kick", "receive")]
        rows.sort(key=lambda d: d["pos"])
        run = []
        for d in rows + [None]:
            if d is None or (run and d["home"] != run[-1]["home"]):
                if any(r["k"] == "turn" for r in run):
                    turns += 1
                    acts += sum(r["k"] == "turn" and r["chosen"].get("type") != "END_TURN" for r in run)
                    e = run[-1]
                    x = e.get("x") or {}
                    last[(e["k"], e["chosen"].get("type"), x.get("action") if e["k"] == "reroll" else None)] += 1
                run = []
            if d is not None:
                run.append(d)
    print(f"{folder}: {len(games)} games, {turns} turns, {acts / max(turns, 1):.2f} activations per turn")
    for k, v in last.most_common(25):
        print(f"   {100 * v / turns:5.1f}%  {v:5d}  {k}")
