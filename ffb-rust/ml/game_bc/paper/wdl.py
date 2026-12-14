"""Wins, draws and losses of the tested agent in arena files.

    python paper/wdl.py <arena.jsonl> [...]

The tested agent is the one that is not the opponent (heuristic or uniform); for a
scripted-against-uniform file it is the scripted agent.
"""
import json
import sys

for path in sys.argv[1:]:
    seen, w, d, l, tf, ta, bad = set(), 0, 0, 0, 0, 0, 0
    for line in open(path):
        r = json.loads(line)
        if r.get("game") in seen:
            continue
        if r.get("error") or not r.get("finished"):
            bad += 1
            continue
        seen.add(r.get("game"))
        agents = (r["home"]["agent"], r["away"]["agent"])
        tested = r.get("pairing")
        me, other = (r["home"], r["away"]) if agents[0] == tested and agents[1] != tested or agents[0] == tested and r.get("game", 0) % 2 == 0 else (r["away"], r["home"])
        if agents[0] != tested:
            me, other = r["away"], r["home"]
        w += me["score"] > other["score"]
        d += me["score"] == other["score"]
        l += me["score"] < other["score"]
        tf += me["score"]
        ta += other["score"]
    n = w + d + l
    print(f"{path.split('/')[-1]}: {n} games ({bad} unfinished), {w} wins {d} draws {l} losses = {100 * w / n:.1f}% / {100 * d / n:.1f}% / {100 * l / n:.1f}%;"
          f" win score {(w + d / 2) / n:.3f}; td {tf / n:.2f} for, {ta / n:.2f} against")
