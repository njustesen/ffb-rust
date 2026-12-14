"""Star players hired before the game, per race: FUMBBL coaches against the network.

    python paper/star_table.py D:/ffb_game_bc/replay_teams_g18 [min team-games per race]

Same replays and team-games as inducement_table.py (only replays every column has). Per race: the
share of team-games that hire a star player and the star hired most often, for the coaches, for
the network's most probable choice (model_t0.jsonl) and for its sampled choice (model_t1.jsonl).
Writes paper/stars.json and paper/star_body.tex (\\starbody).
"""
from __future__ import annotations

import collections
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    folder = sys.argv[1]
    least = int(sys.argv[2]) if len(sys.argv) > 2 else 20
    race, names = {}, {}
    coach = collections.defaultdict(list)  # replay -> [(home, [star position ids])]
    for line in open(os.path.join(folder, "human.jsonl"), encoding="utf-8"):
        r = json.loads(line)
        p = r.get("pregame")
        if r.get("error") or not p:
            continue
        for side in ("home", "away"):
            race[(r["replay"], side == "home")] = p[side].get("race") or "?"
            stars = [h for h in p[side].get("hired") or [] if h.get("type") == "Star"]
            for h in stars:
                names[str(h["position"])] = h["name"]
            coach[r["replay"]].append((side == "home", [str(h["position"]) for h in stars]))

    # the names of the stars only the network hired: from the rosters of the replays' games
    def walk(node):
        if isinstance(node, dict):
            if "positionId" in node and node.get("positionName"):
                names.setdefault(str(node["positionId"]), node["positionName"])
            for v in node.values():
                walk(v)
        elif isinstance(node, list):
            for v in node:
                walk(v)

    for path in sorted(os.listdir(os.path.join(folder, "games"))) if os.path.isdir(os.path.join(folder, "games")) else []:
        try:
            with open(os.path.join(folder, "games", path), encoding="utf-8", errors="replace") as f:
                walk(json.load(f))
        except (OSError, ValueError):
            pass

    def model(name):
        rows = collections.defaultdict(list)
        for line in open(os.path.join(folder, name), encoding="utf-8"):
            r = json.loads(line)
            if r.get("error") or not r.get("finished"):
                continue
            for e in (r.get("home") or {}).get("buy") or []:
                rows[r["replay"]].append((bool(e["home"]), [str(h["position"]) for h in e.get("hired") or [] if h.get("star")]))
        return rows

    columns = {"fumbbl": coach, "greedy": model("model_t0.jsonl"), "sampled": model("model_t1.jsonl")}
    ids = sorted(set.intersection(*(set(v) for v in columns.values())))
    result = {}
    for col, rows in columns.items():
        per = collections.defaultdict(lambda: {"n": 0, "with": 0, "stars": collections.Counter()})
        # the coaches over the whole corpus (the held-out replays alone are too few per race);
        # the network over the held-out replays it played
        for rid in (sorted(rows) if col == "fumbbl" else ids):
            for home, stars in rows[rid]:
                d = per[race.get((rid, home), "?")]
                d["n"] += 1
                d["with"] += bool(stars)
                # counted by NAME: a star's position id differs from roster to roster
                d["stars"].update({names.get(s, "position " + s) for s in stars})
        result[col] = per
    races = sorted((r for r in result["fumbbl"] if result["fumbbl"][r]["n"] >= least),
                   key=lambda r: -result["fumbbl"][r]["with"] / result["fumbbl"][r]["n"])

    def cell(col, r):
        d = result[col].get(r)
        if not d or not d["n"]:
            return 0.0, "", 0.0
        top = d["stars"].most_common(1)
        if not top:
            return 0.0, "", 0.0
        pid, k = top[0]
        return 100 * d["with"] / d["n"], pid, 100 * k / d["n"]

    out = {"replays": len(ids), "races": {}, "all": {}}
    for col in columns:                                   # every race pooled, for fig_stars.py
        pooled, teams, hiring = collections.Counter(), 0, 0
        for d in result[col].values():
            pooled.update(d["stars"])
            teams += d["n"]
            hiring += d["with"]
        out["all"][col] = {"teams": teams, "hiring": hiring,
                           "stars": dict(pooled.most_common())}
        print(f"all races, {col}: {teams} teams, {hiring} hire a star, {sum(pooled.values())} hires of {len(pooled)} stars")
    lines = []
    print(f"{len(ids)} replays; races with at least {least} team-games")
    for r in races:
        cells = {col: cell(col, r) for col in columns}
        out["races"][r] = {"teams": result["fumbbl"][r]["n"],
                           **{col: {"hire": c[0], "top": c[1], "top_share": c[2]} for col, c in cells.items()}}
        print(f"{r:22s} n={result['fumbbl'][r]['n']:3d} " + " | ".join(
            f"{col} {c[0]:5.1f}% {c[1][:26]:26s} {c[2]:4.1f}%" for col, c in cells.items()))

        def tex(c):
            if not c[1]:
                return f"{c[0]:.0f} & --"
            # (the replays spell two names with broken characters)
            short = c[1].replace("¨The Verminator¨ ", "").replace("�", "ä").replace("&", "\\&")
            # (bynames dropped: the table is as wide as the page)
            for byname in (" 'The Animal'", " the Despoiler", " the Unstoppable", " the Squirrel", " the Zoat", " the Loon"):
                short = short.replace(byname, "")
            return f"{c[0]:.0f} & {short} ({c[2]:.0f})"
        for col in columns:                               # every star, for fig_stars.py
            d = result[col].get(r)
            out["races"][r][col]["teams"] = d["n"] if d else 0
            out["races"][r][col]["stars"] = dict(d["stars"].most_common()) if d else {}
        played = result["sampled"][r]["n"] if r in result["sampled"] else 0
        out["races"][r]["network_teams"] = played
        print(f"{'':22s} network team-games {played}")
        lines.append(f"{r} & {result['fumbbl'][r]['n']} & {tex(cells['fumbbl'])} & {played} & "
                     + " & ".join(tex(cells[c]) for c in ("greedy", "sampled")) + " \\\\")
    with open(os.path.join(HERE, "stars.json"), "w", encoding="utf-8") as f:
        json.dump(out, f, indent=1, ensure_ascii=False)
    with open(os.path.join(HERE, "star_body.tex"), "w", encoding="utf-8") as f:
        f.write("\\newcommand{\\starbody}{%\n" + "\n".join(lines) + "\n}\n")


if __name__ == "__main__":
    main()
