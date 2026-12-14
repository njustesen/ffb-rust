"""Paper figure: the full-game policy as built (ml/game_bc/gmodel.py), with the play head, the two
formation heads and the three outcome heads. Reuses the helpers and style of
ml/setup_bc/figures/plot_architecture.py. Writes game_policy_architecture.{pdf,svg,png} next to
this script.

    python figures/plot_architecture_game.py
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "setup_bc", "figures"))
from plot_architecture import P, body, box, pitch, title, wire  # noqa: E402

import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.patches import Circle, Rectangle  # noqa: E402


def main():
    fig, ax = plt.subplots(figsize=(13.1, 5.9))
    ax.set_xlim(0, 148)
    ax.set_ylim(-4.6, 62.5)
    ax.set_aspect("equal")
    ax.axis("off")
    grey, blue, gold, green, red = P["grey"], P["blue_main"], P["gold_dark"], P["green_dark"], P["red_strong"]

    # ---------------------------------------------------------------- inputs
    body(ax, 2, 59.3, "Computed once per game", color=grey, style="italic")
    box(ax, 2, 49, 26, 57.8, P["neutral_soft"], grey)
    title(ax, 3.2, 55.6, "Player attributes, skills")
    body(ax, 3.2, 52.9, "MA ST AG PA AV, cost, injuries")
    body(ax, 3.2, 50.5, "+ skills")

    body(ax, 2, 47.6, "Computed every step", color=grey, style="italic")
    box(ax, 2, 35.6, 26, 46.4, P["neutral_soft"], grey)
    title(ax, 3.2, 44.3, "Player states")
    body(ax, 3.2, 41.7, "up / prone / stunned / KO / …")
    body(ax, 3.2, 39.3, "acted, has ball, moves left,")
    body(ax, 3.2, 36.9, "tackle zones, used skills")

    own = [(13, 6), (13, 8), (12, 7), (14, 3), (15, 11), (11, 5), (10, 9), (9, 7), (16, 7), (8, 3), (7, 11)]
    opp = [(14, 6), (14, 8), (15, 7), (15, 4), (16, 10), (17, 6), (18, 8), (19, 3), (19, 11), (21, 7), (23, 6)]
    title(ax, 2, 33.7, "Board (26 × 15 squares)")
    h = pitch(ax, 2, 17.9, 24, own, opp, current=(9, 7))
    c = 24 / 26.0
    ax.add_patch(Circle((2 + 9.5 * c + 0.33, 17.9 + h - 7.5 * c + 0.33), 0.3, fc=P["highlight"], ec=P["ink"], lw=0.5, zorder=7))

    box(ax, 2, -3.6, 26, 8.4, P["neutral_soft"], grey)
    title(ax, 3.2, 6.3, "Game state")
    body(ax, 3.2, 3.7, "decision kind, half, turn, score,")
    body(ax, 3.2, 1.3, "re-rolls, blitz / pass / foul used,")
    body(ax, 3.2, -1.1, "dice on the table, weather")

    # ---------------------------------------------------------------- two-stage player token
    box(ax, 31, 49, 49, 57.8, P["blue_soft"], blue)
    title(ax, 32.2, 55.6, "Static encoder")
    body(ax, 32.2, 52.9, "Σ skill emb. ⊕ stats")
    body(ax, 32.2, 50.5, "MLP → 16-d, cached")
    wire(ax, [(26, 53.4), (31, 53.4)])

    box(ax, 31, 35.6, 49, 46.4, "#FFF1A8", gold)
    title(ax, 32.2, 44.3, "State mixer")
    body(ax, 32.2, 41.7, "static ⊕ state features")
    body(ax, 32.2, 39.3, "⊕ Σ used-skill emb.")
    body(ax, 32.2, 36.9, "MLP → 32-d token")
    wire(ax, [(26, 41), (31, 41)])
    wire(ax, [(40, 49), (40, 46.4)], blue, 2.0)

    wire(ax, [(49, 41), (54, 41), (54, 8.2)], blue, 2.0, arrow=False)
    body(ax, 55.0, 38.6, "E", color=blue, fontweight="bold")
    body(ax, 55.0, 36.3, "32-d each", color=blue)
    wire(ax, [(26, 26), (54, 26)], arrow=False)
    body(ax, 40, 27.2, "who stands where", color=grey, ha="center", style="italic")
    wire(ax, [(26, 19.4), (54, 19.4)], arrow=False)
    body(ax, 40, 20.6, "acting player", color=grey, ha="center", style="italic")
    for y in (26, 19.4):
        ax.add_patch(Circle((54, y), 0.75, fc=blue, ec="white", lw=0.6, zorder=6))
    wire(ax, [(54, 26), (63, 26)], blue, 2.0)
    wire(ax, [(54, 19.4), (63, 19.4)], gold, 2.0)
    # the dugout encoder, applied to each team: bench and knocked-out tokens -> one embedding
    wire(ax, [(54, 8.2), (56, 8.2)], blue, 2.0)
    box(ax, 56, 2.6, 77, 12.4, "#E4D9F2", "#5B3A8C")
    title(ax, 57.2, 10.3, "Dugout encoder")
    body(ax, 57.2, 7.7, "per team: bench + KO")
    body(ax, 57.2, 5.3, "tokens → 48-d, norm")
    wire(ax, [(77, 10.4), (84, 10.4)], "#5B3A8C", 2.0)
    wire(ax, [(77, 6.6), (84, 6.6)], "#5B3A8C", 2.0)
    body(ax, 80.3, 11.7, "own", color="#5B3A8C", ha="center")
    body(ax, 80.3, 7.9, "opp.", color="#5B3A8C", ha="center")
    wire(ax, [(26, 0.4), (81, 0.4), (81, 4.2), (84, 4.2)])

    # ---------------------------------------------------------------- rules planes + input stack
    box(ax, 58, 50, 82, 57.8, P["neutral_soft"], grey)
    title(ax, 59.2, 55.6, "Rules + tactical planes")
    body(ax, 59.2, 52.6, "legal actions, reach, geometry")
    wire(ax, [(70, 50), (70, 46.4)])

    segments = [(42, 46.4, "26 legal masks", P["red_1"]), (37.8, 42, "6 geometry", P["neutral"]),
                (30.6, 37.8, None, P["green_1"]), (22.6, 30.6, "32 player tokens", P["blue_soft"]),
                (16, 22.6, "32 acting player", "#FFF1A8")]
    for lo, hi, label, colour in segments:
        ax.add_patch(Rectangle((63, lo), 14, hi - lo, fc=colour, ec=P["ink"], lw=0.9, zorder=4))
        if label:
            body(ax, 70, (lo + hi) / 2, label, ha="center")
    body(ax, 70, 35.6, "8 tactical", ha="center")
    body(ax, 70, 32.9, "ball, zones, reach", ha="center", color=grey)
    body(ax, 70, 14.4, "104 × 26 × 15", ha="center")

    # ---------------------------------------------------------------- trunk
    box(ax, 80, 28, 88.5, 34, P["blue_soft"], blue)
    body(ax, 84.25, 32.2, "Conv 3×3", ha="center", fontweight="bold")
    body(ax, 84.25, 29.7, "→ 96 ch", ha="center")
    wire(ax, [(77, 31), (80, 31)])
    wire(ax, [(88.5, 31), (91, 31)])

    box(ax, 91, 20, 108, 42, P["blue_soft"], blue)
    title(ax, 99.5, 40.0, "10 × residual block", ha="center")
    body(ax, 99.5, 37.2, "Norm · ReLU · Conv", ha="center")
    box(ax, 94, 32.7, 105, 35.5, P["green_1"], green, lw=1.1, z=4)
    body(ax, 99.5, 34.1, "FiLM(g)", ha="center", fontweight="bold")
    body(ax, 99.5, 31.0, "Norm · ReLU · Conv", ha="center")
    body(ax, 99.5, 28.2, "+ skip connection", ha="center")
    body(ax, 99.5, 25.4, "dilation, squeeze-excite", ha="center")
    body(ax, 99.5, 22.3, "96 ch, 26 × 15", ha="center", color=grey)

    box(ax, 84, 3, 106, 14, P["green_1"], green)
    title(ax, 85.2, 11.8, "Context MLP")
    body(ax, 85.2, 9.0, "game ⊕ decision ⊕ dugouts")
    body(ax, 85.2, 6.4, "→ 128-d vector g")
    wire(ax, [(99.5, 14), (99.5, 20)], green, 2.0)
    body(ax, 100.6, 17, "g", color=green, fontweight="bold")

    # ---------------------------------------------------------------- the heads
    wire(ax, [(108, 31), (110.6, 31), (110.6, 54.2), (112, 54.2)])
    wire(ax, [(110.6, 46.4), (112, 46.4)])
    wire(ax, [(110.6, 33), (112, 33)])

    box(ax, 112, 50.6, 140, 57.8, P["blue_soft"], blue)
    title(ax, 113.2, 55.6, "Offense formation head")
    body(ax, 113.2, 52.6, "receiving side: 390 squares + skip")

    box(ax, 112, 42.8, 140, 50, P["blue_soft"], blue)
    title(ax, 113.2, 47.8, "Defense formation head")
    body(ax, 113.2, 44.8, "kicking side: 390 squares + skip")

    box(ax, 112, 22.9, 140, 42.2, P["blue_soft"], blue)
    title(ax, 113.2, 40.0, "Play head")
    body(ax, 113.2, 37.3, "25 action types × 390 squares:")
    body(ax, 113.2, 34.9, "activate as move / block / …,")
    body(ax, 113.2, 32.5, "move to, block, pass to, push to")
    body(ax, 113.2, 29.4, "+ 48 without a square:")
    body(ax, 113.2, 27.0, "end turn / action, block die face,")
    body(ax, 113.2, 24.6, "yes / no, purchases, list options")

    wire(ax, [(140, 54.2), (142, 54.2), (142, 19.6), (140, 19.6)])
    wire(ax, [(140, 46.4), (142, 46.4)], arrow=False)
    wire(ax, [(140, 33), (142, 33)], arrow=False)

    box(ax, 112, 14.6, 140, 22.2, P["red_1"], red)
    title(ax, 126, 20.4, "Rule mask + softmax", ha="center")
    body(ax, 126, 17.4, "→ one engine action", ha="center")
    wire(ax, [(82, 54), (85, 54), (85, 60.2), (144.6, 60.2), (144.6, 16.8), (141.8, 16.8)], red, 1.2, arrow=False, ls=(0, (4, 2)))
    wire(ax, [(142.0, 16.8), (140, 16.8)], red, 1.2)
    body(ax, 98, 61.4, "legal mask for this decision", color=red, ha="center", style="italic")

    body(ax, 99.5, 43.6, "2.05 M of the 2.29 M parameters", ha="center", color=grey, style="italic")

    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "game_policy_architecture")
    for ext in ("pdf", "svg", "png"):
        fig.savefig(f"{out}.{ext}", dpi=300, bbox_inches="tight", pad_inches=0.05, facecolor="white")
        print(f"wrote {out}.{ext}")
    plt.close(fig)


if __name__ == "__main__":
    main()
