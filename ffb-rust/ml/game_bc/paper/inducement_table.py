"""Inducements bought before the game: coaches against models, on the same held-out teams.

    python paper/inducement_table.py D:/ffb_game_bc/replay_teams_g15 \
        coaches=human.jsonl "g14 (one at a time)=D:/ffb_game_bc/replay_teams_g14/model_t0.jsonl" \
        "g15 greedy=model_t0.jsonl" "g15 T=1=model_t1.jsonl"

A team-game is one team of one replay (the coaches) or one team of one model game on that replay's
teams. Rows: the share of team-games that buy anything, for underdogs (the opponent's team value at
least 50k higher: free gold to spend) and for the others (only the treasury); the share that buy
each common type; stars and mercenaries hired per team-game. Intervals: 95% bootstrap over replays.
Only replays every column has are counted. Writes paper/inducements.json and
paper/inducement_body.tex (\\inducementbody).
"""
from __future__ import annotations

import collections
import json
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
TYPES = ["prayers", "tempCheerleader", "teamMascot", "bribes", "bloodweiserBabes", "partTimeCoach", "wizard",
         "halflingMasterChef"]
NAMES = {"prayers": "Prayers to Nuffle", "tempCheerleader": "Temp. cheerleaders", "teamMascot": "Team mascot",
         "bribes": "Bribes", "bloodweiserBabes": "Bloodweiser babes", "partTimeCoach": "Part-time coach",
         "wizard": "Wizard", "halflingMasterChef": "Halfling master chef"}


def coach_rows(path):
    """{replay: [(home, bought types, hired n)]} and {replay: {home: underdog}}."""
    rows, dog = {}, {}
    for line in open(path, encoding="utf-8"):
        r = json.loads(line)
        p = r.get("pregame")
        if r.get("error") or not p:
            continue
        rid = r["replay"]
        dog[rid] = {}
        out = []
        for side, other in (("home", "away"), ("away", "home")):
            a, b = p[side], p[other]
            dog[rid][side == "home"] = (b.get("team_value") or 0) - (a.get("team_value") or 0) >= 50_000
            ind = a.get("inducements") or {}
            types = {i["inducementType"]: i["value"] for i in ind.get("inducementArray") or [] if i.get("value", 0) > 0}
            if ind.get("prayers"):
                types["prayers"] = len(ind["prayers"])
            hired = a.get("hired") or []
            stars = sum(h.get("type") == "Star" for h in hired)
            out.append((side == "home", types, (stars, len(hired) - stars)))
        rows[rid] = out
    return rows, dog


def model_rows(path):
    """{replay: [(home, bought types, hired n)]} over the model's games on the replay's teams."""
    rows = collections.defaultdict(list)
    for line in open(path, encoding="utf-8"):
        r = json.loads(line)
        if r.get("error") or not r.get("finished"):
            continue
        for e in (r.get("home") or {}).get("buy") or []:
            hired = e.get("hired") or []
            stars = sum(bool(h.get("star")) for h in hired)
            rows[r["replay"]].append((bool(e["home"]), dict(e.get("bought") or {}), (stars, len(hired) - stars)))
    return rows


def stats(rows, dog, ids):
    """{row: value} over the team-games of `ids`."""
    n = collections.Counter()
    for rid in ids:
        for home, types, hired in rows[rid]:
            under = dog[rid][home]
            stars, mercs = hired
            anything = bool(types) or stars + mercs > 0
            n["dog"] += under
            n["dog_buy"] += under and anything
            n["fav"] += not under
            n["fav_buy"] += (not under) and anything
            n["all"] += 1
            n["stars"] += stars
            n["mercs"] += mercs
            n["star_team"] += stars > 0
            n["merc_team"] += mercs > 0
            for t in TYPES:
                n[t] += t in types
    out = {"underdog buys (%)": 100 * n["dog_buy"] / max(n["dog"], 1),
           "favourite buys (%)": 100 * n["fav_buy"] / max(n["fav"], 1),
           "star player (%)": 100 * n["star_team"] / max(n["all"], 1),
           "mercenary (%)": 100 * n["merc_team"] / max(n["all"], 1),
           "star players per team": n["stars"] / max(n["all"], 1),
           "mercenaries per team": n["mercs"] / max(n["all"], 1)}
    for t in TYPES:
        out[NAMES[t] + " (%)"] = 100 * n[t] / max(n["all"], 1)
    return out


def main():
    folder = sys.argv[1]
    cols = []
    for arg in sys.argv[2:]:
        name, path = arg.split("=", 1)
        cols.append((name, path if os.path.isabs(path) else os.path.join(folder, path)))
    human, dog = coach_rows(os.path.join(folder, "human.jsonl"))
    data = {}
    for name, path in cols:
        data[name] = human if os.path.basename(path) == "human.jsonl" else model_rows(path)
    ids = sorted(set.intersection(*(set(v) for v in data.values())) & set(dog))
    rng = random.Random(0)
    result = {}
    for name in data:
        point = stats(data[name], dog, ids)
        boots = [stats(data[name], dog, [rng.choice(ids) for _ in ids]) for _ in range(500)]
        result[name] = {k: (v, sorted(b[k] for b in boots)[12], sorted(b[k] for b in boots)[487]) for k, v in point.items()}
    rows = list(next(iter(result.values())))
    print(f"{len(ids)} replays in every column")
    print(f"{'':32s}" + "".join(f"{c[:22]:>26s}" for c in result))
    for k in rows:
        print(f"{k:32s}" + "".join(f"{result[c][k][0]:9.2f} [{result[c][k][1]:6.2f},{result[c][k][2]:6.2f}]" for c in result))
    with open(os.path.join(HERE, "inducements.json"), "w") as f:
        json.dump({"replays": len(ids), "rows": result}, f, indent=1)
    with open(os.path.join(HERE, "inducement_body.tex"), "w") as f:
        f.write("\\newcommand{\\inducementbody}{%\n")
        for k in rows:
            label = (k[0].upper() + k[1:]).replace("%", "\\%")
            f.write(label + " & " + " & ".join(f"{result[c][k][0]:.1f}" if "%" in k else f"{result[c][k][0]:.2f}" for c in result) + " \\\\\n")
        f.write("}\n")


if __name__ == "__main__":
    main()
