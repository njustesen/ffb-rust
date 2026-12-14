"""Figure of the report: the star players hired before the game, FUMBBL coaches against the model.

    python paper/fig_stars.py

All races pooled (stars.json, written by star_table.py): per race there are too few hires to
compare. One row per star: the stars the coaches hire most on FUMBBL, and those the model hires
most that are not among them. Bars: the share of all teams that hire the star, for the coaches (the
whole corpus), for the model's sampled purchases and for its most probable (greedy) purchases, both
on the held-out replays' teams. The number at a bar is the number of hires. Writes
paper/fig_stars.pdf/.png.
"""
from __future__ import annotations

import json
import os

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
FUMBBL, SAMPLED, GREEDY = "#3a3a3a", "#e08a1e", "#f3c98b"
SAMPLED_TEXT, MUTED = "#a35f00", "#777777"
FS = 6.5
COACH_TOP, MODEL_EXTRA = 14, 2                            # rows: the coaches' top stars, then the model's own


def tidy(name):
    return name.replace("�", "ä").replace("¨The Verminator¨ ", "")


def main():
    with open(os.path.join(HERE, "stars.json"), encoding="utf-8") as f:
        data = json.load(f)["all"]
    cols = {"fumbbl": ("FUMBBL coaches", FUMBBL, FUMBBL), "sampled": ("Model, sampled", SAMPLED, SAMPLED_TEXT),
            "greedy": ("Model, most probable", GREEDY, SAMPLED_TEXT)}
    share = lambda c, s: 100 * data[c]["stars"].get(s, 0) / max(data[c]["teams"], 1)   # noqa: E731
    stars = list(data["fumbbl"]["stars"])[:COACH_TOP]
    for c in ("sampled", "greedy"):
        stars += [s for s in data[c]["stars"] if s not in stars][:MODEL_EXTRA]
    for c, (label, _, _) in cols.items():
        d = data[c]
        print(f"{label}: {d['teams']} teams, {d['hiring']} hire a star ({100 * d['hiring'] / d['teams']:.1f}%), "
              f"{sum(d['stars'].values())} hires of {len(d['stars'])} stars")
    top = max(share(c, s) for c in cols for s in stars)
    xmax = 0.5 * (int(top / 0.5) + 1)

    plt.rcParams.update({"font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
                         "pdf.fonttype": 42, "savefig.bbox": "tight", "savefig.pad_inches": 0.02})
    fig, ax = plt.subplots(figsize=(3.4, 0.21 * (len(stars) + 1) + 0.55))
    h = 0.26
    for j, s in enumerate(stars):
        if j % 2 == 0:                                   # a faint band behind every other star
            ax.axhspan(j - 0.5, j + 0.5, color="#f4f4f1", zorder=0)
        for k, (c, (_, colour, text)) in enumerate(cols.items()):
            v, n = share(c, s), data[c]["stars"].get(s, 0)
            y = j + (k - 1) * h
            ax.barh(y, v, height=h * 0.92, color=colour, zorder=2)
            if n:
                ax.text(v + 0.012 * xmax, y, str(n), fontsize=FS - 2, va="center", ha="left", color=text, zorder=3)
    if len(stars) > COACH_TOP:                            # below the line: stars only the model favours
        ax.axhline(COACH_TOP - 0.5, color="#9a9a9a", lw=0.5, ls=(0, (3, 2)), zorder=1)
    # the last row: every star not listed, together (hires per 100 teams). Its bars are longer
    # than the axis: they are cut at the edge and carry their value.
    j = len(stars)
    ax.axhline(j - 0.5, color="#9a9a9a", lw=0.5, zorder=1)
    others = {c: sum(n for s, n in data[c]["stars"].items() if s not in stars) for c in cols}
    kinds = {c: sum(1 for s in data[c]["stars"] if s not in stars) for c in cols}
    for k, (c, (label, colour, text)) in enumerate(cols.items()):
        n = others[c]
        v = 100 * n / max(data[c]["teams"], 1)
        y = j + (k - 1) * h
        cut = v > xmax
        ax.barh(y, min(v, xmax * 1.05), height=h * 0.92, color=colour, zorder=2)
        note = f"{v:.1f}%  ({n})" if n else "0"
        if cut:
            ax.text(0.015 * xmax, y - 0.01, f"{v:.1f}%: {n} hires (bar cut)", fontsize=FS - 2,
                    va="center", ha="left", color="white" if c == "fumbbl" else "#3d2400", zorder=3)
        else:
            ax.text(v + 0.012 * xmax, y, note, fontsize=FS - 2, va="center", ha="left", color=text, zorder=3)
        print(f"other stars, {label}: {n} hires of {kinds[c]} stars, {v:.1f} per 100 teams")
    ax.set_yticks(range(len(stars) + 1))
    ax.set_yticklabels([tidy(s) for s in stars] + ["All other stars"], fontsize=FS)
    ax.get_yticklabels()[-1].set_fontstyle("italic")
    ax.set_ylim(len(stars) + 0.5, -0.5)
    ax.set_xlim(0, xmax * 1.05)                           # room for the number at the longest bar
    ticks = [t * 0.5 for t in range(int(xmax / 0.5) + 1)]
    ax.set_xticks(ticks)
    ax.set_xticklabels([f"{t:g}%" for t in ticks])
    ax.xaxis.grid(True, color="#dddddd", lw=0.4, zorder=1)
    ax.set_axisbelow(True)
    ax.set_xlabel("Share of teams that hire the star", fontsize=FS + 0.5, labelpad=2)
    ax.tick_params(axis="x", labelsize=FS, length=1.5, pad=1.5, width=0.4)
    ax.tick_params(axis="y", length=0, pad=2)
    for s in ("top", "right", "left"):
        ax.spines[s].set_visible(False)
    ax.spines["bottom"].set_linewidth(0.4)
    handles = [plt.Rectangle((0, 0), 1, 1, color=colour) for _, colour, _ in cols.values()]
    labels = [f"{label} ({data[c]['teams']:,} teams)" for c, (label, _, _) in cols.items()]
    ax.legend(handles, labels, loc="lower right", bbox_to_anchor=(1.0, 1.0), fontsize=FS, frameon=False,
              handlelength=1.1, handleheight=0.8, borderpad=0.2, labelspacing=0.25, borderaxespad=0.2)
    fig.savefig(os.path.join(HERE, "fig_stars.pdf"))
    for name in ("fig_stars.png", "fig_stars_2.png"):
        try:                                             # a file open in an image viewer is locked
            fig.savefig(os.path.join(HERE, name), dpi=400)
            print("wrote", name)
            break
        except OSError:
            pass


if __name__ == "__main__":
    main()
