"""Figure of the report: human coaches' most common defensive formations and the model's.

    python paper/fig_defence.py

One block per race: on top the three most common formations of human coaches on FUMBBL at the first
kick-off (formation_stats.py), right below them the three formations the model samples most often
for the race's default starting team (formation_model.py). A formation is the set of occupied
squares, so a player is a cross. Each board is the part of the pitch the formations use: the half of
the team setting up, with the halfway line (thick) and the first row of the opponent's half on top;
the dashed lines bound the wide zones. Writes paper/fig_defence.pdf/.png and prints the numbers the
text quotes.
"""
from __future__ import annotations

import json
import os

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
N_RACES = 18                                            # the races with most setups
SHORT = {"Necromantic Horror": "Necromantic", "Old World Alliance": "Old World All.", "Shambling Undead": "Undead"}
H, HALF = 15, 13
OPP = 1.6                                               # rows of the opponent's half shown above the halfway line (labels)
FUMBBL, MODEL = "#3a3a3a", "#3a3a3a"
SAME, OTHER = "#1a8a3a", "#d62728"                      # a model player on a square the FUMBBL formation above also fills / not


def board(ax, squares, depth, colour):
    """Own-frame squares (x towards the opponent, y across) on a board with the opponent on top."""
    ax.set_xlim(0, H)
    ax.set_ylim(depth - OPP, -OPP)                       # row r below the halfway line: x = HALF - 1 - r
    ax.set_aspect("equal")
    ax.add_patch(plt.Rectangle((0, -OPP), H, depth, fc="#f4f6f1", ec="none", zorder=0))
    ax.add_patch(plt.Rectangle((0, -OPP), H, OPP, fc="#e3e6de", ec="none", zorder=0))
    for i in range(1, H):
        ax.plot([i, i], [0, depth - OPP], color="#d3d7cc", lw=0.3, zorder=1)
    for r in range(1, round(depth - OPP)):
        ax.plot([0, H], [r, r], color="#d3d7cc", lw=0.3, zorder=1)
    for y in (4, 11):                                    # wide zones
        ax.plot([y, y], [0, depth - OPP], color="#8d9483", lw=0.5, ls=(0, (3, 2)), zorder=2)
    ax.plot([0, H], [0, 0], color="#4a4f44", lw=1.0, zorder=3)                 # halfway line
    ax.add_patch(plt.Rectangle((0, -OPP), H, depth, fc="none", ec="#8d9483", lw=0.5, zorder=3))
    ax.scatter([y + 0.5 for _, y in squares], [HALF - 1 - x + 0.5 for x, _ in squares], marker="x", s=6.5, lw=0.7,
               color=colour, zorder=4)
    ax.axis("off")


def mirror(squares):
    return {(x, H - 1 - y) for x, y in squares}


def main():
    with open(os.path.join(HERE, "formation_stats.json")) as f:
        stats = json.load(f)
    with open(os.path.join(HERE, "formation_model.json")) as f:
        model = json.load(f)
    rows = []
    # a race needs a formation that came up more than once on both sides, or its "most common" one is arbitrary
    races = [r for r in model if r in stats and stats[r]["top"][0]["count"] > 1 and model[r]["top"][0]["count"] > 1]
    for race in sorted(races, key=lambda r: -stats[r]["n"])[:N_RACES]:
        top, mtop = stats[race]["top"], model[race]["top"]
        ref = {tuple(s) for s in top[0]["squares"]}

        def oriented(t):                                 # the mirror image that is closest to FUMBBL's first
            sq = {tuple(s) for s in t["squares"]}
            return max((sq, mirror(sq)), key=lambda o: len(o & ref))

        human = {frozenset(map(tuple, t["squares"])): (i + 1, t["count"]) for i, t in enumerate(top)}
        sampled = {frozenset(map(tuple, t["squares"])): t["count"] for t in mtop}
        rows.append((race, [(oriented(t), t["count"]) for t in top[:3]], [(oriented(t), t["count"]) for t in mtop[:3]]))
        print(f"{race}: FUMBBL {stats[race]['n']} setups, {stats[race]['distinct']} distinct, top-3 {[t['count'] for t in top[:3]]}; "
              f"model {model[race]['n']} samples, {model[race]['distinct']} distinct, top-3 {[t['count'] for t in mtop[:3]]}")
        print("    model's top-3 on FUMBBL (rank, count):", [human.get(frozenset(map(tuple, t["squares"]))) for t in mtop[:3]],
              "| FUMBBL's top-3 among the samples (count):", [sampled.get(frozenset(map(tuple, t["squares"])), 0) for t in top[:3]],
              "| samples that are a formation used on FUMBBL:",
              round(sum(c for k, c in sampled.items() if k in human) / model[race]["n"], 3),
              "| FUMBBL setups that are a sampled formation:",
              round(sum(c for k, (_, c) in human.items() if k in sampled) / stats[race]["n"], 3))
    deepest = min(x for _, a, b in rows for sq, _ in (a[0], b[0]) for x, _ in sq)
    depth = HALF - deepest + OPP + 1                     # one empty row below the deepest player

    plt.rcParams.update({"font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
                         "pdf.fonttype": 42, "savefig.bbox": "tight", "savefig.pad_inches": 0.02})
    per_row = 6                                          # races side by side: FUMBBL's first on top, the model's below
    nrow = (len(rows) + per_row - 1) // per_row
    # exact layout in inches: the two boards of a race almost touch, little air between races
    width, gap_x, gap_pair, title, gap_row = 7.0, 0.05, 0.025, 0.11, 0.07
    bw = (width - (per_row - 1) * gap_x) / per_row
    bh = bw * depth / H
    block = title + 2 * bh + gap_pair
    height = nrow * block + (nrow - 1) * gap_row
    fig = plt.figure(figsize=(width, height))

    def axes(r, line):
        row, col = divmod(r, per_row)
        top = row * (block + gap_row) + title + line * (bh + gap_pair)
        return fig.add_axes([col * (bw + gap_x) / width, 1 - (top + bh) / height, bw / width, bh / height])

    def label(ax, text):                                 # in the row of the opponent's half
        ax.text(0.45, -0.52 * OPP, text, fontsize=3.6, ha="left", va="center", color="#1f5fae", zorder=5)

    def other(ax, text):
        ax.text(H - 0.45, -0.52 * OPP, text, fontsize=3.6, ha="right", va="center", color="#8a5a00", zorder=5)

    for r, (race, human, own) in enumerate(rows):
        above, c = human[0]
        ax = axes(r, 0)
        board(ax, above, depth, FUMBBL)
        name = ax.set_title(SHORT.get(race, race), loc="left", fontsize=6, pad=1, fontweight="bold")
        ax.annotate(f"n = {stats[race]['n']}", xy=(1, 0), xycoords=name, xytext=(2.5, 0.6), textcoords="offset points",
                    ha="left", va="bottom", fontsize=4.2, color="#8a8a8a", annotation_clip=False)
        label(ax, f"FUMBBL {100 * c / stats[race]['n']:.0f}%")
        # on the right: how often the other side sets up this very formation
        hcount = {frozenset(map(tuple, t["squares"])): t["count"] for t in stats[race]["top"]}
        mcount = {frozenset(map(tuple, t["squares"])): t["count"] for t in model[race]["top"]}
        key = min(frozenset(above), frozenset(mirror(above)), key=sorted)
        other(ax, f"Model {100 * mcount.get(key, 0) / model[race]['n']:.0f}%")
        squares, c = own[0]                              # against FUMBBL's: same square (green) or not (red)
        squares = max((squares, mirror(squares)), key=lambda o: len(o & above))
        ax = axes(r, 1)
        board(ax, squares & above, depth, SAME)
        ax.scatter([y + 0.5 for _, y in squares - above], [HALF - 1 - x + 0.5 for x, _ in squares - above],
                   marker="x", s=6.5, lw=0.7, color=OTHER, zorder=4)
        label(ax, f"Model {100 * c / model[race]['n']:.0f}%")
        key = min(frozenset(squares), frozenset(mirror(squares)), key=sorted)
        other(ax, f"FUMBBL {100 * hcount.get(key, 0) / stats[race]['n']:.0f}%")
    fig.savefig(os.path.join(HERE, "fig_defence.pdf"))
    try:
        fig.savefig(os.path.join(HERE, "fig_defence.png"), dpi=400)
    except OSError:                                     # open in an image viewer
        fig.savefig(os.path.join(HERE, "fig_defence_2.png"), dpi=400)
        print("fig_defence.png is locked; wrote fig_defence_2.png")


if __name__ == "__main__":
    main()
