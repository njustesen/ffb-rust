"""Loss, accuracy and win rate against the scripted agent, per checkpoint of one run.

    python figures/plot_training.py runs/g2

Reads <run>/log.json (gtrain.py), <run>/test.json when present (eval_test.py) and every
<run>/epoch_NN.arena.jsonl (arena.py); writes figures/<run name>_training.png and .pdf.
Three panels on one shared x axis (the checkpoint), each with its own unit: never two scales in
one panel. Paper style: serif type, boxed axes, legends, panel letters, colour-blind-safe colours
that also differ by marker and line style.
"""
from __future__ import annotations

import glob
import json
import math
import os
import re
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.ticker import AutoMinorLocator, PercentFormatter  # noqa: E402

BLUE, VERMILLION, GREEN, GREY = "#0072B2", "#D55E00", "#009E73", "#555555"   # Okabe-Ito
PURPLE = "#CC79A7"
MIN_GAMES = 500


def win_rates(run: str):
    """checkpoint -> (mean win score with a draw as 0.5, standard error, games)."""
    out = {}
    # the human-against-human evaluation (arena.py --matchups human, the default)
    for path in sorted(glob.glob(os.path.join(run, "epoch_*.human.arena.jsonl"))):
        m = re.fullmatch(r"epoch_(\d+)\.human\.arena\.jsonl", os.path.basename(path))
        if not m:
            continue
        wins, seen = [], set()
        with open(path) as f:
            for line in f:
                r = json.loads(line)
                if r.get("error") or not r.get("finished") or r.get("pairing") != "model" or r.get("game") in seen:
                    continue
                seen.add(r.get("game"))
                me, other = (r["home"], r["away"]) if r["home"]["agent"] == "model" else (r["away"], r["home"])
                wins.append(1.0 if me["score"] > other["score"] else 0.5 if me["score"] == other["score"] else 0.0)
        if wins:
            mean = sum(wins) / len(wins)
            se = math.sqrt(sum((w - mean) ** 2 for w in wins) / max(len(wins) - 1, 1) / len(wins))
            out[int(m.group(1))] = (mean, se, len(wins))
    return out


def main():
    # several runs = one training continued: each run's checkpoints follow the previous run's
    # --branch <run>: a second continuation from the same point as the last run (a paired test),
    # drawn with open markers. Win rates need MIN_GAMES games to be drawn.
    argv, branch = sys.argv[1:], None
    if "--branch" in argv:
        i = argv.index("--branch")
        branch = os.path.abspath(argv[i + 1])
        argv = argv[:i] + argv[i + 2:]
    runs = [os.path.abspath(a) for a in argv]
    run = runs[-1]
    log, wins, test, restarts, offset = [], {}, {}, [], 0
    for r in runs:
        with open(os.path.join(r, "log.json")) as f:
            part = json.load(f)
        log += [dict(e, epoch=e["epoch"] + offset) for e in part]
        wins.update({x + offset: v for x, v in win_rates(r).items()})
        if os.path.exists(os.path.join(r, "test.json")):
            with open(os.path.join(r, "test.json")) as f:
                test.update({t["epoch"] + offset: t["test"] for t in json.load(f)})
        last_offset = offset
        offset += len(part)
        restarts.append(offset)
    restarts.pop()                                       # where a new learning-rate schedule starts
    blog, bwins, btest, bx = [], {}, {}, []
    if branch:
        with open(os.path.join(branch, "log.json")) as f:
            blog = [dict(e, epoch=e["epoch"] + last_offset) for e in json.load(f)]
        bwins = {x + last_offset: v for x, v in win_rates(branch).items() if v[2] >= MIN_GAMES}
        if os.path.exists(os.path.join(branch, "test.json")):
            with open(os.path.join(branch, "test.json")) as f:
                btest = {t["epoch"] + last_offset: t["test"] for t in json.load(f)}
            bx = sorted(btest)
    wins = {x: v for x, v in wins.items() if v[2] >= MIN_GAMES}
    bep = [e["epoch"] for e in blog]
    every = 1 if len(log) <= 30 else 3                   # markers every third checkpoint on long runs
    ep = [e["epoch"] for e in log]
    tx = sorted(test)

    plt.rcParams.update({
        "font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
        "mathtext.fontset": "stix", "font.size": 9, "axes.labelsize": 9, "legend.fontsize": 8,
        "xtick.labelsize": 8, "ytick.labelsize": 8, "axes.linewidth": 0.6, "lines.linewidth": 1.2,
        "lines.markersize": 3.5, "xtick.direction": "in", "ytick.direction": "in", "xtick.top": True,
        "ytick.right": True, "xtick.major.width": 0.6, "ytick.major.width": 0.6, "xtick.minor.width": 0.4,
        "ytick.minor.width": 0.4, "legend.frameon": False, "pdf.fonttype": 42, "savefig.bbox": "tight",
        "savefig.pad_inches": 0.03,
    })
    fig, axes = plt.subplots(3, 1, figsize=(3.5 if len(log) <= 70 else 5.2, 6.6), sharex=True,
                             gridspec_kw={"hspace": 0.2})
    for ax, letter in zip(axes, "abc"):
        ax.yaxis.set_minor_locator(AutoMinorLocator(2))
        ax.grid(axis="y", color="#dddddd", linewidth=0.4)
        ax.set_axisbelow(True)
        ax.set_title(f"({letter})", loc="left", fontweight="bold", fontsize=9, pad=3)

    solid, dashed, dotted = "-", (0, (4, 1.5)), (0, (1, 1.5))

    # (a) loss
    ax = axes[0]
    ax.plot(ep, [e["train_nll"] for e in log], color=BLUE, linestyle=solid, marker="o", markevery=every,
            label="Training")
    ax.plot(ep, [e["val"]["nll"] for e in log], color=VERMILLION, linestyle=dashed, marker="s", markevery=every,
            label="Validation")
    if blog:
        ax.plot(bep, [e["train_nll"] for e in blog], color=BLUE, linestyle=solid, marker="o", markevery=every,
                markerfacecolor="white", linewidth=0.8, label="Training, with outcome heads")
        ax.plot(bep, [e["val"]["nll"] for e in blog], color=VERMILLION, linestyle=dashed, marker="s",
                markevery=every, markerfacecolor="white", linewidth=0.8, label="Validation, with outcome heads")
    if tx:
        ax.plot(tx, [test[x]["nll"] for x in tx], color=GREEN, linestyle=dotted, marker="^", markevery=every,
                label="Test")
    if bx:
        ax.plot(bx, [btest[x]["nll"] for x in bx], color=GREEN, linestyle=dotted, marker="^", markevery=every,
                markerfacecolor="white", linewidth=0.8, label="Test, with outcome heads")
    ax.set_ylabel("Negative log-likelihood (nats)")
    top = math.ceil(max(e["train_nll"] for e in log) * 2) / 2          # axis ends on a labelled tick
    ax.set_ylim(0, top)
    ax.set_yticks([i / 2 for i in range(int(top * 2) + 1)])
    ax.legend(loc="lower right", ncol=2 if blog else 1, columnspacing=1.0)

    # (b) top-1 accuracy, validation coaches (and test coaches when scored)
    ax = axes[1]
    for name, key, color, marker in (("All decisions", None, BLUE, "o"), ("Move target", "move", VERMILLION, "s"),
                                     ("Player and action", "turn", GREEN, "^")):
        pick = (lambda v: v["acc"]) if key is None else (lambda v, k=key: v["kinds"][k]["acc"])
        ax.plot(ep, [pick(e["val"]) for e in log], color=color, linestyle=solid, marker=marker, markevery=every,
                label=name)
        if blog:
            ax.plot(bep, [pick(e["val"]) for e in blog], color=color, linestyle=solid, marker=marker,
                    markevery=every, markerfacecolor="white", linewidth=0.8, label="_nolegend_")
        if tx:
            ax.plot(tx, [pick(test[x]) for x in tx], color=color, linestyle=dotted, marker=marker, markerfacecolor="white",
                    markevery=every, markersize=2.5,
                    label="_nolegend_")
    ax.yaxis.set_major_formatter(PercentFormatter(1.0, decimals=0))
    ax.set_ylabel("Top-1 accuracy, validation" + ("\n(dotted, open markers: test)" if tx else ""))
    ax.set_ylim(0, 1)
    ax.set_yticks([0, 0.2, 0.4, 0.6, 0.8, 1.0])
    ax.legend(loc="upper right")

    # (c) win rate against the scripted agent
    ax = axes[2]
    ax.axhline(0.5, color=GREY, linewidth=0.6, linestyle=(0, (3, 2)), label="Parity with scripted agent")
    if wins:
        xs = sorted(wins)
        n = sorted({wins[x][2] for x in xs})
        games = f"{n[0]}" if len(n) == 1 else f"{n[0]}-{n[-1]}"
        ax.errorbar(xs, [wins[x][0] for x in xs], yerr=[1.96 * wins[x][1] for x in xs], color=BLUE, marker="o",
                    capsize=2, capthick=0.6, elinewidth=0.6,
                    label=f"Model (mean $\\pm$ 95% CI, $n = {games}$ games)")
    for x in sorted(bwins):
        ax.errorbar([x + 1.5], [bwins[x][0]], yerr=[1.96 * bwins[x][1]], color=PURPLE, marker="D", capsize=2,
                    capthick=0.6, elinewidth=0.6, markerfacecolor="white",
                    label=f"With outcome heads ($n = {bwins[x][2]}$; shifted right)")
    ax.set_ylim(0, 1)
    ax.set_yticks([0, 0.2, 0.4, 0.6, 0.8, 1.0])
    ax.set_ylabel("Win rate vs. scripted agent\n(human v human, draw = 0.5)")
    ax.set_xlabel("Training checkpoint (6 per pass over the data)")
    first = min([ep[0]] + list(wins))                     # checkpoint 0 = the untrained model
    step = 3 if ep[-1] <= 24 else 6 if ep[-1] <= 72 else 12
    ax.set_xticks([x for x in range(first, ep[-1] + 1) if x % step == 0])
    ax.xaxis.set_minor_locator(AutoMinorLocator(step))
    for a in axes:
        for x in restarts:
            a.axvline(x + 0.5, color=GREY, linewidth=0.5, linestyle=(0, (1, 2)))
    if restarts:
        axes[0].annotate("learning rate\nrestarted", (restarts[0] + 0.5, axes[0].get_ylim()[1]), xytext=(3, -3),
                         textcoords="offset points", va="top", fontsize=7, color=GREY)
    ax.set_xlim(first - 0.5, ep[-1] + (2.5 if bwins else 0.5))
    ax.legend(loc="lower right")
    fig.align_ylabels(axes)

    stem = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        "_".join(os.path.basename(r) for r in runs) + "_training")
    for ext in ("png", "pdf"):
        for n in range(20):                               # a file open in a viewer is locked on Windows
            path = f"{stem}.{ext}" if n == 0 else f"{stem}_v{n + 1}.{ext}"
            try:
                fig.savefig(path, dpi=300)
                print(path)
                break
            except OSError:
                continue
    for x in sorted(wins):
        print(f"  checkpoint {x:2d}: win {wins[x][0]:.3f} +-{1.96 * wins[x][1]:.3f} ({wins[x][2]} games)")


if __name__ == "__main__":
    main()
