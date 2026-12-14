"""Figure of the report: FUMBBL replays by year and ruleset, estimated from the 113-replay sample.

    python paper/fig_corpus.py

Counts per year and ruleset are those of REPLAY_CORPUS_REPORT.md (sample of one replay per slice
of the id range). Each sampled replay stands for (ids / slices) x availability replays.
Writes paper/fig_corpus.pdf and .png.
"""
from __future__ import annotations

import os

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
BLUE, VERMILLION, GREEN, INK = "#0072B2", "#D55E00", "#009E73", "#222222"
PER_SAMPLE = 1_966_000 * 0.83 / 113 / 1000          # thousand replays per sampled replay (113 found)
YEARS = list(range(2011, 2027))
# sampled replays per year, by ruleset (2021 and 2026 are split at the ruleset switches)
BB2016 = [9, 9, 9, 9, 8, 7, 7, 6, 5, 10, 4, 0, 0, 0, 0, 0]
BB2020 = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 6, 6, 5, 5, 1]
BB2025 = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5]
USED = 2224


def main():
    assert sum(BB2016) == 83 and sum(BB2020) == 25 and sum(BB2025) == 5
    plt.rcParams.update({
        "font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
        "mathtext.fontset": "stix", "font.size": 8, "axes.labelsize": 8, "xtick.labelsize": 7,
        "ytick.labelsize": 7, "axes.linewidth": 0.6, "xtick.direction": "in", "ytick.direction": "in",
        "pdf.fonttype": 42, "savefig.bbox": "tight", "savefig.pad_inches": 0.02,
    })
    fig, ax = plt.subplots(figsize=(3.4, 1.85))
    bottom = [0.0] * len(YEARS)
    total = sum(BB2016) + sum(BB2020) + sum(BB2025)
    # shares are those of the id ranges between the ruleset switches (the corpus report), not of the sample
    for counts, color, label in ((BB2016, BLUE, "BB2016 (74%)"), (BB2020, VERMILLION, "BB2020 (22%)"),
                                 (BB2025, GREEN, "BB2025 (4%)")):
        h = [c * PER_SAMPLE for c in counts]
        ax.bar(YEARS, h, bottom=bottom, width=0.78, color=color, edgecolor="white", linewidth=0.4, label=label)
        bottom = [b + x for b, x in zip(bottom, h)]
    del total
    # the replays used here: a dashed outline around the top of the green (BB2025) part of the 2026
    # bar. To scale it would be 3% of the green part, too thin to see as a box, so it is drawn at
    # a fixed visible height and the caption says so.
    box = USED / 1000                                  # to scale
    ax.bar([2026], [box], bottom=[bottom[-1] - box], width=0.78, facecolor="none", edgecolor="#D62728", linewidth=0.45,
           linestyle=(0, (0.7, 0.7)), label=f"This study ({USED:,}/~70,000 BB2025 replays)")
    ax.legend(loc="upper left", bbox_to_anchor=(-0.01, 1.04), ncol=2, frameon=False, fontsize=6.8, handlelength=0.9,
              handletextpad=0.4, columnspacing=1.2, labelspacing=0.3)
    ax.set_ylim(0, 190)
    ax.set_yticks([0, 50, 100, 150])
    ax.set_yticklabels(["0", "50k", "100k", "150k"])
    ax.set_ylabel("Estimated FUMBBL replays")
    ax.set_xlim(2010.3, 2026.7)
    ax.set_xticks([2011, 2014, 2017, 2020, 2023, 2026])
    ax.grid(axis="y", color="#e2e2e2", linewidth=0.4)
    ax.set_axisbelow(True)
    for side in ("top", "right"):
        ax.spines[side].set_visible(False)
    for ext in ("pdf", "png"):
        fig.savefig(os.path.join(HERE, f"fig_corpus.{ext}"), dpi=300)
    print("thousand replays per sampled replay %.1f" % PER_SAMPLE)


if __name__ == "__main__":
    main()
