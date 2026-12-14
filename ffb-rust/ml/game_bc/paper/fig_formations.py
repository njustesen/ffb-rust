"""Figure of the report: kick-off formations chosen by the policy for different teams.

    python paper/fig_formations.py

One panel per match-up recorded by record_formations.py: the pitch as the game client drew it when
both teams had set up for the first kick-off, so each panel shows one defensive formation (the
kicking team) and one offensive formation (the receiving team). Writes paper/fig_formations.pdf/.png.
"""
from __future__ import annotations

import glob
import json
import os

import cv2
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

from record_formations import MATCHUPS, OUT  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
W, H = 26, 15
PITCH_X, PITCH_Y, CELL = 147, 23, 30
NAMES = {"wood_elf": "Wood Elf", "lizardman": "Lizardmen"}


def name(race):
    return NAMES.get(race, race.replace("_", " ").title())


def first_kickoff(prefix):
    """(last replay position of the first kick-off's setup, {home: formation kind})."""
    rows = []
    for f in glob.glob(prefix + ".*.jsonl"):
        with open(f) as fh:
            rows += [json.loads(line) for line in fh]
    setup = sorted((d for d in rows if d["k"] == "setup"), key=lambda d: d["pos"])
    group = [setup[0]]
    for d in setup[1:]:
        if d["pos"] - group[-1]["pos"] > 40:
            break
        group.append(d)
    return group[-1]["pos"], {d["home"]: d.get("formation") for d in group}


def frame_at(video, pos):
    with open(video + ".frames") as f:
        frames = [int(line) for line in f if line.strip()]
    idx = max(i for i, p in enumerate(frames) if p <= pos)
    cap = cv2.VideoCapture(video)
    cap.set(cv2.CAP_PROP_POS_FRAMES, idx)
    ok, frame = cap.read()
    cap.release()
    if not ok:
        raise SystemExit(f"cannot read frame {idx} of {video}")
    frame = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB)
    return frame[PITCH_Y:PITCH_Y + H * CELL, PITCH_X:PITCH_X + W * CELL]


def main():
    plt.rcParams.update({"font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
                         "pdf.fonttype": 42, "savefig.bbox": "tight", "savefig.pad_inches": 0.02})
    fig, axes = plt.subplots(1, 4, figsize=(7.0, 1.2), gridspec_kw={"wspace": 0.03})
    for ax, letter, (home, away, seed) in zip(axes.flat, "abcd", MATCHUPS):
        prefix = f"{OUT}/{home}_model_v_{away}_model_seed{seed}.policy"
        last, kinds = first_kickoff(prefix)
        # two positions on: both formations are confirmed, the ball is not yet kicked
        ax.imshow(frame_at(f"{OUT}/{home}_v_{away}.mp4", last + 2), interpolation="lanczos")
        ax.axis("off")
        role = {side: ("offence" if str(kinds.get(side, "")).lower().startswith("off") else "defence") for side in (True, False)}
        ax.set_title(f"({letter}) {name(home)} v {name(away)}", loc="left",
                     fontsize=6.5, pad=2, fontweight="bold")
        print(home, away, "setup ends at", last, kinds)
    for ext in ("pdf", "png"):
        fig.savefig(os.path.join(HERE, f"fig_formations.{ext}"), dpi=400)


if __name__ == "__main__":
    main()
