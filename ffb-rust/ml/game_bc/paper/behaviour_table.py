"""Behaviour of coaches and of the model on the same teams (run_replay_teams.py).

    python paper/behaviour_table.py D:/ffb_game_bc/replay_teams_g12 [model_t0.jsonl ...]

Coaches: the held-out replays the model played (both teams of each). Model: its games on the teams
of those replays. Every number is per team and game, or a share of the turns named; the interval
is a 95% bootstrap over replays (a replay's games and both its teams stay together). Also prints
the coaches' numbers over the whole corpus and what was bought before the game. Writes
paper/behaviour.json and paper/behaviour_body.tex.
"""
from __future__ import annotations

import collections
import json
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))

# name -> (label, numerator, denominator) over the summed counts of a set of team-games
ROWS = [
    ("td", "Touchdowns per game", lambda s: s["score"], lambda s: s["n"]),
    ("ball", "Turns ending with the ball (\\%)", lambda s: 100 * s["ball_turns"], lambda s: s["turns"]),
    ("cage4", "\\quad of those, in a full cage (\\%)", lambda s: 100 * s["c4"], lambda s: s["ball_turns"]),
    ("cage3", "\\quad of those, three or four corners (\\%)", lambda s: 100 * (s["c3"] + s["c4"]), lambda s: s["ball_turns"]),
    ("adjacent", "\\quad team-mates next to the carrier", lambda s: s["adjacent"], lambda s: s["ball_turns"]),
    ("free", "Turns with a free touchdown, per game", lambda s: s["free_td_turns"], lambda s: s["n"]),
    ("free_scored", "\\quad scored in that turn (\\%)", lambda s: 100 * s["free_td_scored"], lambda s: s["free_td_turns"]),
    ("stall_ok", "Stall turns per game, drive scored", lambda s: s["stall_turns_ok"], lambda s: s["n"]),
    ("stall_failed", "Stall turns per game, drive not scored", lambda s: s["stall_turns_failed"], lambda s: s["n"]),
    ("stall_drive_ok", "Stalled drives that scored (\\%)", lambda s: 100 * s["stall_drives_ok"],
     lambda s: s["stall_drives_ok"] + s["stall_drives_failed"]),
    ("ottd", "One-turn touchdowns per game", lambda s: s["one_turn_tds"], lambda s: s["n"]),
    ("ottd_drive", "\\quad per drive received (\\%)", lambda s: 100 * s["one_turn_tds"], lambda s: s["drives_received"]),
    ("turnovers", "Turnovers per 16 turns", lambda s: 16 * s["turnovers"], lambda s: s["checked_turns"]),
    ("to_share", "\\quad share of turns (\\%)", lambda s: 100 * s["turnovers"], lambda s: s["checked_turns"]),
    ("to_unused", "\\quad players left unused", lambda s: s["unused"], lambda s: s["turnovers"]),
    ("cage_faced", "Turns facing a full cage, per game", lambda s: s["cage_turns_faced"], lambda s: s["n"]),
    ("dives", "\\quad cage dives per such turn", lambda s: s["cage_dives"], lambda s: s["cage_turns_faced"]),
    ("dives_freed", "\\quad dives freeing the ball (\\%)", lambda s: 100 * s["cage_dives_ball_lost"], lambda s: s["cage_dives"]),
]
KEYS = ["score", "turns", "ball_turns", "adjacent", "free_td_turns", "free_td_scored", "stall_turns_ok", "stall_turns_failed",
        "stall_drives_ok", "stall_drives_failed", "drives_received", "one_turn_tds"]
NEW = ["checked_turns", "turnovers", "cage_turns_faced", "cage_dives", "cage_dives_ball_lost"]


def team_game(side):
    s = {k: side[k] for k in KEYS}
    # files written before the turnover and cage-dive counters lack them: those rows come out empty
    for k in NEW:
        s[k] = side.get(k, 0)
    s["unused"] = sum(side.get("turnover_unused", []))
    s["c3"], s["c4"], s["n"] = side["corners"][3], side["corners"][4], 1
    return s


def total(rows):
    out = collections.Counter()
    for s in rows:
        out.update(s)
    return out


def stats(by_replay, seed=0, rounds=1000):
    """{row: (value, low, high)} over {replay: [team-game counts]}."""
    ids = sorted(by_replay)
    sums = {r: total(by_replay[r]) for r in ids}
    def value(sample):
        t = collections.Counter()
        for r in sample:
            t.update(sums[r])
        return {name: (num(t) / den(t) if den(t) else float("nan")) for name, _, num, den in ROWS}
    point = value(ids)
    rng = random.Random(seed)
    boots = [value([rng.choice(ids) for _ in ids]) for _ in range(rounds)]
    out = {}
    for name, _, _, _ in ROWS:
        v = sorted(b[name] for b in boots if b[name] == b[name])
        out[name] = (point[name], v[int(0.025 * len(v))], v[int(0.975 * len(v)) - 1]) if v else (point[name], float("nan"), float("nan"))
    return out


def main():
    folder = sys.argv[1]
    files = sys.argv[2:] or ["model_t0.jsonl"]
    human_all, pregame = {}, {}
    with open(os.path.join(folder, "human.jsonl"), encoding="utf-8") as f:
        for line in f:
            r = json.loads(line)
            if r.get("error") or r.get("end_check") != "OK":
                continue
            human_all[r["replay"]] = [team_game(r["home"]), team_game(r["away"])]
            pregame[r["replay"]] = r.get("pregame")
    columns, notes = {}, {}
    played = None
    for name in files:
        games, bad, bought, gold = collections.defaultdict(list), 0, collections.Counter(), []
        with open(os.path.join(folder, name)) as f:
            for line in f:
                r = json.loads(line)
                if r.get("error") or not r.get("finished"):
                    bad += 1
                    continue
                b = r["behaviour"]
                games[r["replay"]] += [team_game(b["home"]), team_game(b["away"])]
                for side in ("home", "away"):
                    for buy in r[side].get("buy") or []:
                        gold.append(buy["gold"])
                        bought.update(buy["bought"])
        columns[name] = games
        notes[name] = {"games": sum(len(v) for v in games.values()) // 2, "replays": len(games), "unfinished": bad,
                       "buy prompts": len(gold), "with gold": sum(g >= 50000 for g in gold), "bought": dict(bought)}
        played = set(games) if played is None else played & set(games)
    played &= set(human_all)
    human = {r: human_all[r] for r in played}
    result = {"coaches (same replays)": stats(human), "coaches (all replays)": stats(human_all)}
    for name, games in columns.items():
        result[name] = stats({r: games[r] for r in played})
    hired = collections.Counter()
    bought_h = collections.Counter()
    for r in played:
        for side in ("home", "away"):
            p = (pregame[r] or {}).get(side) or {}
            hired.update(h["type"] for h in p.get("hired", []))
            for i in (p.get("inducements") or {}).get("inducementArray", []):
                bought_h[i["inducementType"]] += i["value"]
    print(f"{len(played)} replays; coaches' team-games {2 * len(played)}; whole corpus {len(human_all)} replays")
    for name, n in notes.items():
        print(name, n)
    print("coaches hired:", dict(hired), "| coaches' inducements:", dict(bought_h))
    cols = list(result)
    print(f"{'':44s}" + "".join(f"{c[:24]:>26s}" for c in cols))
    for name, label, _, _ in ROWS:
        print(f"{label.replace(chr(92) + 'quad', '  ').replace(chr(92) + '%', '%'):44s}"
              + "".join(f"{result[c][name][0]:9.2f} [{result[c][name][1]:6.2f},{result[c][name][2]:6.2f}]" for c in cols))
    with open(os.path.join(HERE, "behaviour.json"), "w") as f:
        json.dump({"replays": len(played), "notes": notes, "hired": hired, "coach_inducements": bought_h, "rows": result}, f, indent=1)
    show = ["coaches (same replays)"] + list(columns)
    with open(os.path.join(HERE, "behaviour_body.tex"), "w") as f:
        f.write("\\newcommand{\\behaviourbody}{%\n")
        for name, label, _, _ in ROWS:
            cells = " & ".join(f"{result[c][name][0]:.2f} & [{result[c][name][1]:.2f}, {result[c][name][2]:.2f}]" for c in show)
            f.write(f"{label} & {cells} \\\\\n")
        f.write("}\n")


if __name__ == "__main__":
    main()
