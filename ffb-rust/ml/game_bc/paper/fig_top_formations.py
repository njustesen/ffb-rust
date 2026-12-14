"""Figure of the report: the most common kick-off formations, and which races use them.

    python paper/fig_top_formations.py [offense]

Top row: the formations human coaches on FUMBBL set up most often at the first kick-off, over all
races (formation_stats.py, the whole corpus). Bottom row: the formations the model samples most
often in the same situations (formation_model.py). Below each board, the races that use the
formation most on that side, with the share of the race's setups that are this formation: one bar
for FUMBBL, one for the model. A formation is the set of occupied squares, a formation and its
mirror image count as one. Only the races the model was run on (20 setups or more) are counted, so
both sides cover the same setups. Writes paper/fig_top_formations[_offense].pdf/.png and prints
the numbers.
"""
from __future__ import annotations

import collections
import json
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

from fig_defence import H, HALF, OPP  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
TOP, RACES = 6, 5
SHORT = {"Underworld Denizens": "Underworld", "Imperial Nobility": "Imp. Nobility", "Chaos Renegade": "Renegade",
         "Old World Alliance": "Old World", "Shambling Undead": "Undead", "Chaos Chosen": "Chosen",
         "Necromantic Horror": "Necromantic"}
FUMBBL, MODEL = "#3a3a3a", "#e08a1e"
FS = 6.0                                                 # the smallest text, in points at text width


def board(ax, squares, depth):
    """Own-frame squares (x towards the opponent, y across) on a board with the opponent on top."""
    ax.set_xlim(0, H)
    ax.set_ylim(depth - OPP, -OPP)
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
    ax.scatter([y + 0.5 for _, y in squares], [HALF - 1 - x + 0.5 for x, _ in squares], marker="x", s=11, lw=0.9,
               color=FUMBBL, zorder=4)
    ax.axis("off")


def main():
    kind = sys.argv[1] if len(sys.argv) > 1 else "defense"
    tag = "" if kind == "defense" else f"_{kind}"
    with open(os.path.join(HERE, f"formation_stats{tag}.json")) as f:
        stats = json.load(f)
    with open(os.path.join(HERE, f"formation_model{tag}.json")) as f:
        model = json.load(f)
    races = [r for r in model if isinstance(model[r], dict) and r in stats]
    n = {r: stats[r]["n"] for r in races}
    key = lambda t: tuple(map(tuple, t["squares"]))                         # noqa: E731
    count = {"FUMBBL": {r: {key(t): t["count"] for t in stats[r]["top"]} for r in races},
             "Model": {r: {key(t): t["count"] for t in model[r]["top"]} for r in races}}
    total = sum(n.values())
    pooled = {}
    for side in count:
        c = collections.Counter()
        for r in races:
            c.update(count[side][r])
        pooled[side] = c
    print(f"{len(races)} races, {total} setups; distinct formations: FUMBBL {len(pooled['FUMBBL'])}, model {len(pooled['Model'])}")

    cells = []                                           # (row side, formation, races shown)
    for side in ("FUMBBL", "Model"):
        for form, c in sorted(pooled[side].items(), key=lambda kv: (-kv[1], kv[0]))[:TOP]:
            share = lambda s, r: count[s][r].get(form, 0) / n[r]            # noqa: E731
            fav = [r for r in sorted(races, key=lambda r: (-share(side, r), -n[r]))[:RACES] if share(side, r) > 0]
            cells.append((side, form, fav))
            other = "Model" if side == "FUMBBL" else "FUMBBL"
            print(f"{side} top: {c} of {total} ({100 * c / total:.1f}%), on the other side {pooled[other].get(form, 0)} "
                  f"({100 * pooled[other].get(form, 0) / total:.1f}%), used by {sum(form in count[side][r] for r in races)} races")
    deepest = min(x for _, form, _ in cells for x, _ in form)
    depth = HALF - deepest + OPP + 1
    top_share = max(count[s][r].get(form, 0) / n[r] for _, form, fav in cells for r in fav for s in count)
    xmax = 10 * max(1, -(-100 * top_share // 10))        # the next multiple of 10 %

    plt.rcParams.update({"font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
                         "pdf.fonttype": 42, "savefig.bbox": "tight", "savefig.pad_inches": 0.02})
    # exact layout in inches: board, then the bars with the race names on their left
    width, gap_x, title, gap_bar, line, axis, gap_row, left = 7.0, 0.1, 0.13, 0.04, 0.105, 0.12, 0.1, 0.52
    bw = (width - (TOP - 1) * gap_x) / TOP
    bh = bw * depth / H
    bar_h = RACES * line
    block = title + bh + gap_bar + bar_h + axis
    height = 2 * block + gap_row
    fig = plt.figure(figsize=(width, height))
    for i, (side, form, fav) in enumerate(cells):
        row, col = divmod(i, TOP)
        x0 = col * (bw + gap_x)
        y0 = row * (block + gap_row) + title
        ax = fig.add_axes([x0 / width, 1 - (y0 + bh) / height, bw / width, bh / height])
        board(ax, set(form), depth)
        other = "Model" if side == "FUMBBL" else "FUMBBL"
        ax.set_title(f"{side} {100 * pooled[side].get(form, 0) / total:.1f}%", loc="left", fontsize=FS + 1, pad=1.5, fontweight="bold")
        ax.text(0.4, -0.5 * OPP, f"{other} {100 * pooled[other].get(form, 0) / total:.1f}%", fontsize=FS, ha="left",
                va="center", color="#a35f00" if other == "Model" else FUMBBL, zorder=5)
        bx = fig.add_axes([(x0 + left) / width, 1 - (y0 + bh + gap_bar + bar_h) / height, (bw - left - 0.04) / width, bar_h / height])
        for j, r in enumerate(fav):
            f_, m_ = count["FUMBBL"][r].get(form, 0) / n[r], count["Model"][r].get(form, 0) / n[r]
            bx.barh(j - 0.2, 100 * f_, height=0.4, color=FUMBBL, label="FUMBBL" if j == 0 else None)
            bx.barh(j + 0.2, 100 * m_, height=0.4, color=MODEL, label="Model" if j == 0 else None)
        bx.set_yticks(range(len(fav)))
        bx.set_yticklabels([SHORT.get(r, r) for r in fav], fontsize=FS)
        bx.set_ylim(RACES - 0.5, -0.5)
        bx.set_xlim(0, xmax)
        bx.set_xticks([0, xmax / 2, xmax])
        bx.set_xticklabels(["0%", f"{xmax / 2:.0f}%", f"{xmax:.0f}%"])
        bx.tick_params(axis="x", labelsize=FS, length=1.5, pad=1, width=0.4)
        bx.tick_params(axis="y", length=0, pad=1.5)
        for s in ("top", "right", "left"):
            bx.spines[s].set_visible(False)
        bx.spines["bottom"].set_linewidth(0.4)
    fig.savefig(os.path.join(HERE, f"fig_top_formations{tag}.pdf"))
    for name in (f"fig_top_formations{tag}.png", f"fig_top_formations{tag}_2.png", f"fig_top_formations{tag}_3.png"):
        try:                                             # a file open in an image viewer is locked
            fig.savefig(os.path.join(HERE, name), dpi=400)
            print("wrote", name)
            break
        except OSError:
            pass


if __name__ == "__main__":
    main()
