"""Results figure of the report: the training of the final model, and its results in games.

    python paper/fig_results.py            (from anywhere)

The final model was trained from scratch in one schedule of 12 epochs (runs/g9_scratch, 141
checkpoints). Panel (a) is its loss, panel (b) the score of
its checkpoints in games against the scripted agent and against the uniform-random agent
(win = 1, draw = 0.5). Writes paper/fig_results.pdf and .png.
"""
from __future__ import annotations

import glob
import json
import math
import os
import re

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.ticker import AutoMinorLocator  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
BLUE, VERMILLION, GREEN, GREY = "#0072B2", "#D55E00", "#009E73", "#555555"
LIGHT = "#b8b8b8"
MIN_GAMES = 150
GAMES = 200                                              # games played per point (unfinished ones are dropped)
RUNS = ((os.environ.get("FFB_RUN", "g12_dugout_norm"), 4 / 47),)                             # run, epochs per checkpoint (4 of 47 shards)


def scores(run: str, suffix: str):
    """checkpoint -> (mean score with a draw as 0.5, 95% half-width, games) against one opponent."""
    out = {}
    for path in glob.glob(os.path.join(ROOT, "runs", run, f"epoch_*.human{suffix}.arena.jsonl")):
        m = re.fullmatch(rf"epoch_(\d+)\.human{re.escape(suffix)}\.arena\.jsonl", os.path.basename(path))
        if not m:
            continue
        vals, seen = [], set()
        with open(path) as f:
            for line in f:
                r = json.loads(line)
                if r.get("error") or not r.get("finished") or r.get("pairing") != "model" or r.get("game") in seen:
                    continue
                if r.get("game", 0) >= GAMES:                      # every point of the plot from the same number of games
                    continue
                seen.add(r["game"])
                me, other = (r["home"], r["away"]) if r["home"]["agent"] == "model" else (r["away"], r["home"])
                vals.append(1.0 if me["score"] > other["score"] else 0.5 if me["score"] == other["score"] else 0.0)
        if len(vals) >= MIN_GAMES:
            mean = sum(vals) / len(vals)
            out[int(m.group(1))] = (mean, 1.96 * math.sqrt(sum((v - mean) ** 2 for v in vals) / (len(vals) - 1) / len(vals)), len(vals))
    return out


def main():
    plt.rcParams.update({
        "font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
        "mathtext.fontset": "stix", "font.size": 8, "axes.labelsize": 8, "legend.fontsize": 7,
        "xtick.labelsize": 7, "ytick.labelsize": 7, "axes.linewidth": 0.6, "lines.linewidth": 1.1,
        "lines.markersize": 3, "xtick.direction": "in", "ytick.direction": "in", "xtick.top": True,
        "ytick.right": True, "legend.frameon": False, "pdf.fonttype": 42, "savefig.bbox": "tight",
        "savefig.pad_inches": 0.02,
    })
    xs, train, val, starts, start = [], [], [], [], 0.0
    scripted, random_ = {}, {}
    cuts, best = [], None                                             # learning-rate cuts, the final checkpoint
    for run, per in RUNS:
        with open(os.path.join(ROOT, "runs", run, "log.json")) as f:
            log = json.load(f)
        starts.append(start)
        cuts += [start + b["epoch"] * per for a, b in zip(log, log[1:]) if a.get("lr") and b.get("lr") and b["lr"] < a["lr"]]
        low = min(log, key=lambda e: e["val"]["nll"])
        best = (start + low["epoch"] * per, low["val"]["nll"])
        for e in log:
            xs.append(start + e["epoch"] * per)
            train.append(e["train_nll"])
            val.append(e["val"]["nll"])
        for target, suffix in ((scripted, ""), (random_, ".vs_uniform")):
            for ck, v in scores(run, suffix).items():
                target[start + ck * per] = v
        start += len(log) * per
    end = start

    fig, axes = plt.subplots(1, 2, figsize=(7.0, 2.0), gridspec_kw={"wspace": 0.22})
    for ax, letter in zip(axes, "ab"):
        ax.yaxis.set_minor_locator(AutoMinorLocator(2))
        ax.grid(axis="y", color="#e2e2e2", linewidth=0.4)
        ax.set_axisbelow(True)
        ax.set_title(f"({letter})", loc="left", fontweight="bold", fontsize=8, pad=2)
        for s in starts[1:]:
            ax.axvline(s, color=GREY, linewidth=0.5, linestyle=(0, (1, 2)))
        for c in cuts:                                                # the learning rate was cut here
            ax.axvline(c, color=GREY, linewidth=0.5, linestyle=(0, (1, 2)))
        ax.set_xlim(-0.3, end + 0.5)
        ax.set_xticks(range(0, int(end) + 1, 2))
        ax.set_xlabel("Epochs")

    other = os.environ.get("FFB_RUN_OTHER")                           # the same recipe with another seed, in light grey
    oscore = {}
    if other:
        per = RUNS[0][1]
        with open(os.path.join(ROOT, "runs", other, "log.json")) as f:
            olog = json.load(f)
        ox = [e["epoch"] * per for e in olog]
        axes[0].plot(ox, [e["train_nll"] for e in olog], color=LIGHT, linewidth=0.7, zorder=1)
        axes[0].plot(ox, [e["val"]["nll"] for e in olog], color=LIGHT, linewidth=0.7, linestyle=(0, (4, 1.5)), zorder=1,
                     label="Other seed")
        oscore = {ck * per: v for ck, v in scores(other, "").items() if ck > 0}
        ok = [0.0] + sorted(oscore)
        axes[1].errorbar(ok, [scripted[0.0][0]] + [oscore[k][0] for k in ok[1:]],
                         yerr=[scripted[0.0][1]] + [oscore[k][1] for k in ok[1:]], color=LIGHT, marker="o", markersize=1.4,
                         capsize=1.8, capthick=0.6, elinewidth=0.6, linewidth=0.7, zorder=1,
                         label="Other seed, scripted agent")

    ax = axes[0]
    ax.plot(xs, train, color=BLUE, label="Training")
    ax.plot(xs, val, color=VERMILLION, linestyle=(0, (4, 1.5)), label="Validation")
    ax.plot([best[0]], [best[1]], marker="o", markersize=3.2, markerfacecolor="none", markeredgecolor="black",
            markeredgewidth=0.7, linestyle="none", label="Final model")
    ax.set_ylim(0.85, 1.5)
    ax.set_ylabel("Policy loss (nats)")
    def legend(ax, **kw):                                             # the other seed last
        h, lab = ax.get_legend_handles_labels()
        order = sorted(range(len(lab)), key=lambda i: lab[i].startswith("Other seed"))
        ax.legend([h[i] for i in order], [lab[i] for i in order], **kw)

    legend(ax, loc="upper center", bbox_to_anchor=(0.45, 1.0))

    ax = axes[1]
    ax.axhline(0.5, color=GREY, linewidth=0.6, linestyle=(0, (3, 2)))
    for data, color, marker, label in ((random_, GREEN, "s", "Against the random agent"),
                                       (scripted, BLUE, "o", "Against the scripted agent")):
        x = sorted(data)
        ax.errorbar(x, [data[k][0] for k in x], yerr=[data[k][1] for k in x], color=color, marker=marker, markersize=1.6,
                    capsize=1.8, capthick=0.6, elinewidth=0.6, linewidth=0.7, label=label, clip_on=False, zorder=5)
    ax.set_ylim(0, 1.0)
    ax.set_yticks([0, 0.25, 0.5, 0.75, 1.0])
    ax.set_ylabel("Score (win = 1, draw = 0.5)")
    legend(ax, loc="lower right")
    for ext in ("pdf", "png"):
        try:
            fig.savefig(os.path.join(HERE, f"fig_results.{ext}"), dpi=300)
        except OSError as e:                                          # the file is open in a viewer
            print("not written:", e)
    for name, data in (("scripted", scripted), ("random", random_), ("other seed", oscore)):
        print(name, {round(k, 2): (round(v[0], 3), round(v[1], 3), v[2]) for k, v in sorted(data.items())})


if __name__ == "__main__":
    main()
