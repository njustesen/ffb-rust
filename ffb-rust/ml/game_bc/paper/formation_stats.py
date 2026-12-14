"""The most common human defensive formations at the first kick-off, as binary boards.

    python paper/formation_stats.py [offense]

Reads ml/setup_bc/data/setups_h.jsonl. A setup counts when it is the defence of the first kick-off
of the game (first half, no turn played, 0-0), in nice weather, in BB2025, with eleven players placed
and every player of the team available. (Asking also that no player has a skill beyond those of
their position leaves no setup at all for most races, so developed teams are included.)
A formation is the set of occupied squares in the frame of the team setting up (own end zone at
x = 0); a formation and its mirror image across the long axis count as one. Writes
paper/formation_stats.json (formation_stats_offense.json for the receiving side): per race, the number of setups and every formation with its count and
its most common variant (the assignment of positions to its squares that most setups share),
as [x, y, position id] in the orientation of the formation's squares, with its replay.
"""
from __future__ import annotations

import collections
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "..", "..", "setup_bc", "data", "setups_h.jsonl")
W, H = 26, 15


def canon(placed):
    """(canonical squares, the placements [(x, y, position)] in that orientation)."""
    a = sorted(placed)
    b = sorted((x, H - 1 - y, p) for x, y, p in placed)
    ka, kb = tuple((x, y) for x, y, _ in a), tuple((x, y) for x, y, _ in b)
    return (ka, a) if ka <= kb else (kb, b)


def common_variant(insts):
    """The most common assignment of positions to the squares of one formation (a variant and its
    mirror image count as one where the squares are symmetric); ties go to the variant whose
    placements are most common over all setups of the formation. Returns (index into insts, count)."""
    def key(inst):
        a = tuple(sorted(inst))
        b = tuple(sorted((x, H - 1 - y, p) for x, y, p in inst))
        return min(a, b) if {(x, y) for x, y, _ in a} == {(x, y) for x, y, _ in b} else a

    votes = collections.Counter(v for inst in insts for v in inst)
    count = collections.Counter(key(inst) for inst in insts)
    i = max(range(len(insts)), key=lambda i: (count[key(insts[i])], sum(votes[v] for v in insts[i])))
    return i, count[key(insts[i])]


def qualifying(kind="defense"):
    """Yields (race, setup record, side setting up, its placements [(x, y, position)] in its own frame)."""
    with open(DATA, encoding="utf-8") as f:
        for line in f:
            r = json.loads(line)
            if not (r["edition"] == "bb2025" and r["kind"] == kind and r["half"] == 1 and r["drive"] == 0
                    and r["weather"] == "Nice Weather" and r["home"]["turn"] == 0 and r["away"]["turn"] == 0
                    and r["home"]["score"] + r["away"]["score"] == 0):
                continue
            me = "home" if r["setting_home"] else "away"
            own = [p for p in r["players"] if p["side"] == me]
            placed = [p for p in own if p["x"] is not None]
            if len(placed) != 11 or any(p["x"] is None and p["state"] != "RESERVE" for p in own):
                continue
            cx = (lambda x: x) if r["setting_home"] else (lambda x: W - 1 - x)
            yield r[me]["race"], r, me, [(cx(p["x"]), p["y"], p["position_id"]) for p in placed]


def main():
    kind = sys.argv[1] if len(sys.argv) > 1 else "defense"
    by_race = collections.defaultdict(lambda: collections.defaultdict(list))
    for race, r, me, placed in qualifying(kind):
        key, inst = canon(placed)
        by_race[race][key].append((inst, r["replay_id"], me))
    out = {}
    for race, forms in sorted(by_race.items(), key=lambda kv: -sum(len(v) for v in kv[1].values())):
        n = sum(len(v) for v in forms.values())
        top = []
        for key, insts in sorted(forms.items(), key=lambda kv: (-len(kv[1]), kv[0])):
            i, c = common_variant([inst for inst, _, _ in insts])
            inst, replay, side = insts[i]
            top.append({"squares": list(key), "count": len(insts), "example": inst, "variant_count": c, "replay": replay,
                        "side": side})
        out[race] = {"n": n, "distinct": len(forms), "top": top}
        if n >= 20:
            print(f"{race.encode('ascii', 'replace').decode():22s} {n:4d} setups, {len(forms):3d} distinct; top {[t['count'] for t in top[:5]]}"
                  f"; their most common variants {[t['variant_count'] for t in top[:3]]}")
    with open(os.path.join(HERE, "formation_stats.json" if kind == "defense" else f"formation_stats_{kind}.json"), "w") as f:
        json.dump(out, f)


if __name__ == "__main__":
    main()
