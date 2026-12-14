"""Race distribution of the dataset and of its three splits.

    python paper/fig_races.py [human.jsonl]

One unit is a team in a game (a replay has two). "All" counts every team of the corpus; a split
counts the teams whose decisions are in it (the coach-level split of ml/setup_bc/train.py; a
training coach's team against a held-out coach is in no split). Reads the races from the lines of
`ffb-replay behaviour` (run_replay_teams.py). Writes paper/fig_races.pdf/.png and prints the table;
with FFB_COACH_SPLIT=<file> (the split of ml/setup_bc/make_split.py) paper/fig_races_v2.pdf/.png.
"""
from __future__ import annotations

import collections
import json
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(ROOT, "..", "setup_bc"))
from train import bucket, split_of  # noqa: E402

RARE = 5                                                 # races with this many teams or fewer are combined
COLOURS = {"All": "#9a9a9a", "Train": "#3a3a3a", "Validation": "#2b7bba", "Test": "#e08a1e"}


def main():
    human = sys.argv[1] if len(sys.argv) > 1 else "D:/ffb_game_bc/replay_teams_g12/human.jsonl"
    with open(os.path.join(ROOT, "..", "setup_bc", "data", "coaches.json")) as f:
        coaches = json.load(f)
    counts = {k: collections.Counter() for k in COLOURS}
    dropped = collections.Counter()
    coach_sets = collections.defaultdict(set)
    with open(human, encoding="utf-8") as f:
        for line in f:
            r = json.loads(line)
            rid = r["replay"]
            if rid not in coaches or "pregame" not in r:
                continue
            for side in ("home", "away"):
                race = r["pregame"][side]["race"]
                counts["All"][race] += 1
                coach = coaches[rid][side]["coach"]
                coach_sets[bucket(coach)].add(coach)
                s = split_of({"replay_id": rid, "setting_home": side == "home"}, coaches)
                if s is None:
                    dropped[bucket(coach)] += 1
                else:
                    counts[{"train": "Train", "val": "Validation", "test": "Test"}[s]][race] += 1
    total = {k: sum(c.values()) for k, c in counts.items()}
    a = lambda s: s.encode("ascii", "replace").decode()                     # noqa: E731
    print("teams:", total, "| in no split, by the coach's group:", dict(dropped))
    print("coaches:", {k: len(v) for k, v in coach_sets.items()})
    races = [r for r, c in counts["All"].most_common() if c > RARE]
    rest = {k: total[k] - sum(c[r] for r in races) for k, c in counts.items()}
    print("races with a team:", {k: len(c) for k, c in counts.items()})
    for k in ("Train", "Validation", "Test"):
        tv = 0.5 * sum(abs(counts[k][r] / total[k] - counts["All"][r] / total["All"]) for r in counts["All"])
        missing = [a(r) for r in races if counts[k][r] == 0]
        few = [f"{a(r)} {counts[k][r]}" for r in races if 0 < counts[k][r] < 10]
        print(f"{k}: total variation from All {tv:.3f}; of the {len(races)} races shown none: {missing}; fewer than 10 teams: {few}")

    plt.rcParams.update({"font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
                         "pdf.fonttype": 42, "savefig.bbox": "tight", "savefig.pad_inches": 0.02})
    fig, ax = plt.subplots(figsize=(max(7.0, 0.27 * (len(races) + 1)), 2.6))
    w = 0.2
    for j, (k, c) in enumerate(counts.items()):
        ax.bar([i + (j - 1.5) * w for i in range(len(races) + 1)],
               [100 * c[r] / total[k] for r in races] + [100 * rest[k] / total[k]], width=w, color=COLOURS[k],
               label=f"{k} ({total[k]:,} teams)")
    ax.set_xticks(range(len(races) + 1))
    ax.set_xticklabels(races + ["Other"], rotation=55, ha="right", va="center", rotation_mode="anchor", fontsize=7)
    ax.set_ylabel("Share of teams (%)", fontsize=8)
    ax.tick_params(axis="y", labelsize=7)
    ax.grid(axis="y", color="#d9d9d9", lw=0.5)
    ax.set_axisbelow(True)
    ax.tick_params(axis="x", length=2.5, pad=2)
    ax.set_xlim(-0.6, len(races) + 0.6)
    for s in ("top", "right"):
        ax.spines[s].set_visible(False)
    ax.set_ylim(0, ax.get_ylim()[1] * 1.12)                # room for the legend above the bars
    ax.legend(fontsize=7, frameon=False, ncol=4, loc="upper center")
    tag = "_v2" if os.environ.get("FFB_COACH_SPLIT") else ""   # the split of make_split.py
    fig.savefig(os.path.join(HERE, f"fig_races{tag}.pdf"))
    for name in (f"fig_races{tag}.png", f"fig_races{tag}_2.png", f"fig_races{tag}_3.png"):
        try:                                             # a file open in an image viewer is locked
            fig.savefig(os.path.join(HERE, name), dpi=300)
            print("wrote", name)
            break
        except OSError:
            pass

    print(f"{len(races)} races shown, {len(counts['All']) - len(races)} combined")

if __name__ == "__main__":
    main()
