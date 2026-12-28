"""The decisions a run's STOPs cost (m37 r16).

A game that STOPs is cut short: the positions after the STOP are never compared. Per run
directory (its games.tsv), this prints the STOPped games by reason, the decisions they played,
and the decisions they would have played had they run to the end, estimated as the mean
decisions of the finished games of the same agent (games.tsv `agent`):

    python -I docs/fast/tools/stop_cost.py RUN_DIR [RUN_DIR ...]
"""
import csv
import sys
from collections import defaultdict


def cost(run):
    with open(f"{run}/games.tsv", newline="", encoding="utf-8") as f:
        rows = list(csv.DictReader(f, delimiter="\t"))
    done = defaultdict(list)
    for r in rows:
        if not r["stop"] and r["out"] == "0" and r["panic"] == "0":
            done[r["agent"]].append(int(r["decisions"]))
    mean = {a: sum(v) / len(v) for a, v in done.items() if v}
    by = defaultdict(lambda: [0, 0, 0.0])
    for r in rows:
        if not r["stop"]:
            continue
        d = int(r["decisions"])
        # "no progress: N decisions on one state": the N repeated decisions moved nothing.
        if r["stop"].startswith("no progress: "):
            d = max(0, d - int(r["stop"].split()[2]))
        lost = max(0.0, mean.get(r["agent"], 0.0) - d)
        b = by[r["stop"]]
        b[0] += 1
        b[1] += d
        b[2] += lost
    games = sum(len(v) for v in done.values())
    total = sum(int(r["decisions"]) for r in rows)
    print(f"{run}: {len(rows)} games, {total} decisions; finished games' mean decisions "
          + ", ".join(f"{a} {m:.0f}" for a, m in sorted(mean.items())) + f" ({games} games)")
    lost_all = 0.0
    for why, (n, d, lost) in sorted(by.items(), key=lambda x: -x[1][0]):
        lost_all += lost
        print(f"  {n:5d} games, {d:7d} decisions played, {lost:9.0f} lost (mean {lost / n:.0f}): {why}")
    share = 100.0 * lost_all / (total + lost_all) if total else 0.0
    print(f"  lost in all: {lost_all:.0f} decisions ({share:.2f} % of the run's decisions had they run on)")


if __name__ == "__main__":
    for run in sys.argv[1:]:
        cost(run)
