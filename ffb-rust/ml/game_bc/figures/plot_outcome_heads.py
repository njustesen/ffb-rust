"""Loss and accuracy of the outcome heads (game, half, drive), per checkpoint of one run.

    python figures/plot_outcome_heads.py runs/g4_value

Reads <run>/log.json (gtrain.py --value-weight) and <run>/test.json when present; writes
figures/<run name>_outcome_heads.png and .pdf. Two panels, one unit each. Each head has one colour;
its thin horizontal line is the score of always predicting the class shares (the prior).
"""
from __future__ import annotations

import json
import math
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.ticker import AutoMinorLocator, PercentFormatter  # noqa: E402

BLUE, VERMILLION, GREEN, GREY = "#0072B2", "#D55E00", "#009E73", "#555555"   # Okabe-Ito
HEADS = (("game", "Match result", BLUE, "o"), ("half", "This half", VERMILLION, "s"),
         ("drive", "This drive", GREEN, "^"))


def main():
    run = os.path.abspath(sys.argv[1])
    with open(os.path.join(run, "log.json")) as f:
        log = [e for e in json.load(f) if "values" in e["val"]]
    test = {}
    if os.path.exists(os.path.join(run, "test.json")):
        with open(os.path.join(run, "test.json")) as f:
            test = {t["epoch"]: t["test"]["values"] for t in json.load(f) if "values" in t["test"]}
    ep, tx = [e["epoch"] for e in log], sorted(test)

    plt.rcParams.update({
        "font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
        "mathtext.fontset": "stix", "font.size": 9, "axes.labelsize": 9, "legend.fontsize": 8,
        "xtick.labelsize": 8, "ytick.labelsize": 8, "axes.linewidth": 0.6, "lines.linewidth": 1.2,
        "lines.markersize": 3.5, "xtick.direction": "in", "ytick.direction": "in", "xtick.top": True,
        "ytick.right": True, "legend.frameon": False, "pdf.fonttype": 42, "savefig.bbox": "tight",
        "savefig.pad_inches": 0.03,
    })
    fig, axes = plt.subplots(2, 1, figsize=(4.6, 5.4), sharex=True, gridspec_kw={"hspace": 0.18})
    for ax, letter in zip(axes, "ab"):
        ax.yaxis.set_minor_locator(AutoMinorLocator(2))
        ax.grid(axis="y", color="#dddddd", linewidth=0.4)
        ax.set_axisbelow(True)
        ax.set_title(f"({letter})", loc="left", fontweight="bold", fontsize=9, pad=3)

    ax = axes[0]
    ax.plot(ep, [e["train_value_nll"] for e in log], color=GREY, linestyle=(0, (4, 1.5)), marker="x", markevery=3,
            label="Training, mean of the three heads")
    for key, name, color, marker in HEADS:
        ax.plot(ep, [e["val"]["values"][key]["nll"] for e in log], color=color, marker=marker, markevery=3,
                label=f"{name}, validation")
        ax.axhline(log[-1]["val"]["values"][key]["prior_nll"], color=color, linewidth=0.6, linestyle=(0, (1, 1.5)))
        if tx:
            ax.plot(tx, [test[x][key]["nll"] for x in tx], color=color, marker=marker, markerfacecolor="white",
                    linestyle=(0, (1, 1.5)), markevery=3, label="_nolegend_")
    ax.set_ylabel("Negative log-likelihood (nats)\n(thin dotted: class-share prior)")
    top = math.ceil(max(e["val"]["values"][k]["nll"] for e in log for k, *_ in HEADS) * 2) / 2
    ax.set_ylim(0, top)
    ax.set_yticks([i / 2 for i in range(int(top * 2) + 1)])
    ax.legend(loc="lower center", bbox_to_anchor=(0.5, 1.07), ncol=2, columnspacing=1.0)

    ax = axes[1]
    for key, name, color, marker in HEADS:
        ax.plot(ep, [e["val"]["values"][key]["acc"] for e in log], color=color, marker=marker, markevery=3,
                label=f"{name}, validation")
        ax.axhline(log[-1]["val"]["values"][key]["prior_acc"], color=color, linewidth=0.6, linestyle=(0, (1, 1.5)))
        if tx:
            ax.plot(tx, [test[x][key]["acc"] for x in tx], color=color, marker=marker, markerfacecolor="white",
                    linestyle=(0, (1, 1.5)), markevery=3, label="_nolegend_")
    ax.yaxis.set_major_formatter(PercentFormatter(1.0, decimals=0))
    ax.set_ylabel("Top-1 accuracy, 3 classes\n(thin dotted: most frequent class)")
    ax.set_ylim(0, 1)
    ax.set_yticks([0, 0.2, 0.4, 0.6, 0.8, 1.0])
    ax.set_xlabel("Training checkpoint of the outcome-heads run (6 per pass over the data)"
                  + ("\nDotted lines with open markers: test coaches" if tx else ""))
    ax.set_xticks([x for x in range(0, ep[-1] + 1, 6)])
    ax.set_xlim(0.5, ep[-1] + 0.5)
    ax.legend(loc="lower right")
    fig.align_ylabels(axes)

    stem = os.path.join(os.path.dirname(os.path.abspath(__file__)), os.path.basename(run) + "_outcome_heads")
    for ext in ("png", "pdf"):
        for n in range(20):                               # a file open in a viewer is locked on Windows
            path = f"{stem}.{ext}" if n == 0 else f"{stem}_v{n + 1}.{ext}"
            try:
                fig.savefig(path, dpi=300)
                print(path)
                break
            except OSError:
                continue
    for e in log[5::6]:
        v = e["val"]["values"]
        print(f"  checkpoint {e['epoch']:2d}: train {e['train_value_nll']:.3f}  " + "  ".join(
            f"{k} nll {v[k]['nll']:.3f} acc {v[k]['acc']:.3f}" for k, *_ in HEADS))
    v = log[-1]["val"]["values"]
    print("  prior: " + "  ".join(f"{k} nll {v[k]['prior_nll']:.3f} acc {v[k]['prior_acc']:.3f}" for k, *_ in HEADS))


if __name__ == "__main__":
    main()
