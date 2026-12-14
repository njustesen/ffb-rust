"""Figure of the report: what the policy outputs on three decisions of one game, on the real pitch.

    python paper/fig_policy.py [plain video] [log prefix]

The pitch is cropped from the game client's own rendering (the plain video recorded by watch.py,
with <video>.frames giving the replay position of every frame); the policy's probabilities from
the logs written by serve.py --log-prefix are drawn on top. Writes paper/fig_policy.pdf and .png.
"""
from __future__ import annotations

import glob
import json
import os
import sys

import cv2
import numpy as np
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.patches import Circle, Rectangle  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
W, H = 26, 15
PITCH_X, PITCH_Y, CELL = 147, 23, 30               # the pitch inside the client window (policy_video.py)
GLOW = "#FFE94A"


def squares(d):
    grid = {}
    for t, x, y, p in d["acts"]:
        if x is not None and x >= 0:
            grid[(x, y)] = grid.get((x, y), 0.0) + p
    return grid


def pick(rows, kind, lo, hi, want=None):
    best, score = None, -1
    for d in rows:
        if d["k"] != kind or not (lo <= d["pos"] <= hi) or (want and not want(d)):
            continue
        grid = squares(d)
        if not grid:
            continue
        top = max(grid.values())
        s = sum(1 for v in grid.values() if v >= 0.02) - 20 * abs(top - 0.4)
        if s > score:
            best, score = d, s
    return best


def pitch_at(video, frames, pos):
    """The pitch as the client drew it when the replay stood at `pos` (the last such frame)."""
    idx = max(i for i, p in enumerate(frames) if p <= pos)
    cap = cv2.VideoCapture(video)
    cap.set(cv2.CAP_PROP_POS_FRAMES, idx)
    ok, frame = cap.read()
    cap.release()
    if not ok:
        raise SystemExit(f"cannot read frame {idx} of {video}")
    frame = cv2.cvtColor(frame, cv2.COLOR_BGR2RGB)
    return frame[PITCH_Y:PITCH_Y + H * CELL, PITCH_X:PITCH_X + W * CELL]


def draw(ax, img, d, title):
    ax.imshow(img, extent=(-0.5, W - 0.5, H - 0.5, -0.5), interpolation="lanczos")
    grid = squares(d)
    top = max(grid.values())
    for (x, y), p in grid.items():
        if p >= 0.004:
            ax.add_patch(Rectangle((x - 0.5, y - 0.5), 1, 1, facecolor=GLOW, edgecolor="none",
                                   alpha=0.10 + 0.42 * min(1.0, (p / top) ** 0.6)))
    # no markings on the pitch besides the shading: the caption says which player and which action
    ax.set_xlim(-0.5, W - 0.5)
    ax.set_ylim(H - 0.5, -0.5)
    ax.axis("off")
    ax.set_title(title, loc="left", fontsize=7.5, pad=2, fontweight="bold")


def main():
    video = sys.argv[1] if len(sys.argv) > 1 else "D:/ffb_game_bc/replays/human_v_orc_value_heads.plain.mp4"
    prefix = sys.argv[2] if len(sys.argv) > 2 else "D:/ffb_game_bc/replays/human_model_v_orc_model_seed1.policy"
    with open(video + ".frames") as f:
        frames = [int(line) for line in f if line.strip()]
    rows = []
    for name in glob.glob(prefix + ".*.jsonl"):
        with open(name) as fh:
            rows += [json.loads(line) for line in fh]
    rows.sort(key=lambda d: d["pos"])
    last = rows[-1]["pos"]
    picks = (
        # a defensive setup a few placements in: the defending side sets up first, so only its own
        # players are on the pitch
        (pick(rows, "setup", 0, last, lambda d: 3 <= len(d["players"]) <= 7 and d.get("formation") == "defense"
              and d["chosen"].get("x") is not None), "(a) Defensive setup"),
        (pick(rows, "turn", last // 5, last, lambda d: d.get("ball")), "(b) Player activation"),
        (pick(rows, "move", last // 5, last, lambda d: d.get("ball")), "(c) Move action"),
    )
    plt.rcParams.update({"font.family": "serif", "font.serif": ["STIXGeneral", "Times New Roman", "DejaVu Serif"],
                         "pdf.fonttype": 42, "savefig.bbox": "tight", "savefig.pad_inches": 0.02})
    fig, axes = plt.subplots(1, 3, figsize=(7.0, 1.6), gridspec_kw={"wspace": 0.04})
    for ax, (d, title) in zip(axes, picks):
        draw(ax, pitch_at(video, frames, d["pos"]), d, title)
        if d["k"] == "setup":
            # The bench under the pitch: the players of this side still to be placed in this setup,
            # in order, the next one outlined. The client does not draw the bench in a replay, so
            # each icon is cut from the frame after its own placement, where it stands on its square;
            # a player the policy leaves on the bench borrows the icon of a team-mate of its position.
            bench = [r for r in rows if r["k"] == "setup" and r["home"] == d["home"] and r.get("formation") == d.get("formation")
                     and 0 <= r["pos"] - d["pos"] <= 30]
            icons, by_label = [], {}
            for r in bench:
                c = r["chosen"]
                if c.get("x") is not None:
                    after = pitch_at(video, frames, r["pos"] + 1)
                    by_label[r.get("label")] = after[c["y"] * CELL:(c["y"] + 1) * CELL, c["x"] * CELL:(c["x"] + 1) * CELL]
            for r in bench:
                c = r["chosen"]
                if c.get("x") is not None:
                    after = pitch_at(video, frames, r["pos"] + 1)
                    icons.append(after[c["y"] * CELL:(c["y"] + 1) * CELL, c["x"] * CELL:(c["x"] + 1) * CELL])
                elif r.get("label") in by_label:
                    icons.append(by_label[r.get("label")])
            gap = 4
            strip = np.full((CELL, len(icons) * (CELL + gap), 3), 255, dtype=np.uint8)
            for i, icon in enumerate(icons):
                strip[:, i * (CELL + gap) + gap // 2:i * (CELL + gap) + gap // 2 + CELL] = icon
            scale = 1.0
            inset = ax.inset_axes([0.0, -0.165, strip.shape[1] * scale / (W * CELL), CELL * scale / (H * CELL)])
            inset.imshow(strip, interpolation="lanczos")
            inset.add_patch(Rectangle((gap / 2 - 1.5, -0.5), CELL + 2, CELL, facecolor="none", edgecolor="#222222", linewidth=1.0,
                                      clip_on=False))
            inset.set_xlim(-3, strip.shape[1])
            inset.set_ylim(CELL + 1, -2)
            inset.axis("off")
            team = "Human" if d["home"] else "Orc"
            ax.text(strip.shape[1] * scale / (W * CELL) + 0.02, -0.165 + CELL * scale / (H * CELL) / 2,
                    f"{team} bench (outlined: next to place)", transform=ax.transAxes,
                    fontsize=5.2, va="center", ha="left")
        print(title, "pos", d["pos"], "chosen", d["chosen"], "label", d.get("label"))
    for ext in ("pdf", "png"):
        fig.savefig(os.path.join(HERE, f"fig_policy.{ext}"), dpi=400)


if __name__ == "__main__":
    main()
