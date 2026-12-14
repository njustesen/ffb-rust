"""The policy network (Fig. arch), drawn with matplotlib. v2 adds the inducement head: the pre-game
purchases decided from both rosters, the star and mercenary candidates and the team values,
without the board.

    python paper/fig_architecture.py          -> paper/fig_architecture_v2.pdf / .png
"""
from __future__ import annotations

import os

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.patches import FancyArrowPatch, FancyBboxPatch, Rectangle

HERE = os.path.dirname(os.path.abspath(__file__))
W, H = 1100, 655

GREY = ("#f2f2f2", "#6b6b6b")
BLUE = ("#dce8f6", "#1f5a9e")
YELLOW = ("#fdf1b8", "#b8860b")
GREEN = ("#dff0d8", "#3a9a3a")
PURPLE = ("#e7ddf3", "#6b3fa0")
RED = ("#f6d5d5", "#c03030")
NEW = ("#fde4c8", "#d2691e")
INK = "#222222"
SOFT = "#777777"

fig = plt.figure(figsize=(W / 100, H / 100))
ax = fig.add_axes([0, 0, 1, 1])
ax.set_xlim(0, W)
ax.set_ylim(H, 0)
ax.axis("off")


def box(x, y, w, h, colors, title=None, lines=(), size=7.6, title_size=8.6, lw=1.6, tag=None):
    face, edge = colors
    ax.add_patch(FancyBboxPatch((x, y), w, h, boxstyle="round,pad=0,rounding_size=7", fc=face, ec=edge, lw=lw))
    ty = y + 15
    if title:
        ax.text(x + 9, ty, title, fontsize=title_size, fontweight="bold", color=INK, va="center")
        ty += 18
    for line in lines:
        ax.text(x + 9, ty, line, fontsize=size, color=INK, va="center")
        ty += 15
    if tag:
        ax.text(x + w - 8, y + 13, tag, fontsize=7.5, fontweight="bold", color="white", va="center", ha="right",
                bbox=dict(boxstyle="round,pad=0.25", fc=NEW[1], ec="none"))


def arrow(points, color=INK, lw=1.3, dashed=False, head=True):
    xs, ys = zip(*points)
    ax.plot(xs[:-1] + (xs[-1],), ys[:-1] + (ys[-1],), color=color, lw=lw, ls="--" if dashed else "-",
            solid_capstyle="butt") if not head else None
    if head:
        for (x0, y0), (x1, y1) in zip(points[:-2], points[1:-1]):
            ax.plot([x0, x1], [y0, y1], color=color, lw=lw, ls="--" if dashed else "-")
        ax.add_patch(FancyArrowPatch(points[-2], points[-1], arrowstyle="-|>", mutation_scale=11, color=color, lw=lw,
                                     ls="--" if dashed else "-", shrinkA=0, shrinkB=0))


def note(x, y, text, color=SOFT, size=7.8, ha="left", style="italic", weight="normal"):
    ax.text(x, y, text, fontsize=size, color=color, ha=ha, va="center", style=style, fontweight=weight)


# ---- inputs ---------------------------------------------------------------------------------------
note(20, 28, "Computed once per game")
box(20, 40, 196, 62, GREY, "Player attributes, skills", ["MA ST AG PA AV, cost, injuries", "+ skills"])
box(236, 40, 150, 62, BLUE, "Static encoder", ["Σ skill emb. ⊕ stats", "MLP → 16-d, cached"])
arrow([(216, 71), (236, 71)])
note(20, 115, "Computed every step")
box(20, 125, 196, 78, GREY, "Player states", ["up / prone / stunned / KO / …", "acted, has ball, moves left,",
                                               "tackle zones, used skills"])
box(236, 125, 150, 78, YELLOW, "State mixer", ["static ⊕ state features", "⊕ Σ used-skill emb.", "MLP → 32-d embedding"])
arrow([(311, 102), (311, 125)], color=BLUE[1], lw=1.8)
arrow([(216, 164), (236, 164)])

# board
ax.text(20, 219, "Board (26 × 15 squares)", fontsize=9, fontweight="bold", color=INK, va="center")
bx, by, bw, bh = 20, 234, 180, 104
ax.add_patch(Rectangle((bx, by), bw / 2, bh, fc="#e3f2df", ec="none"))
for i in range(27):
    ax.plot([bx + i * bw / 26] * 2, [by, by + bh], color="#c9c9c9", lw=0.4)
for j in range(16):
    ax.plot([bx, bx + bw], [by + j * bh / 15] * 2, color="#c9c9c9", lw=0.4)
ax.add_patch(Rectangle((bx, by), bw, bh, fc="none", ec="#444444", lw=1.0))
ax.plot([bx + bw / 2] * 2, [by, by + bh], color="#444444", lw=1.0)
for (px, py, c) in [(8, 3, BLUE[1]), (11, 5, BLUE[1]), (12, 7, BLUE[1]), (11, 9, BLUE[1]), (8, 11, BLUE[1]),
                    (6, 7, BLUE[1]), (10, 13, BLUE[1]), (12, 2, BLUE[1]), (14, 4, RED[1]), (14, 7, RED[1]),
                    (14, 10, RED[1]), (17, 5, RED[1]), (17, 9, RED[1]), (20, 7, RED[1]), (15, 12, RED[1]),
                    (18, 2, RED[1]), (16, 7, RED[1])]:
    ax.add_patch(plt.Circle((bx + (px + 0.5) * bw / 26, by + (py + 0.5) * bh / 15), 2.4, color=c))
ax.add_patch(Rectangle((bx + 9 * bw / 26, by + 7 * bh / 15), bw / 26, bh / 15, fc="#f5d000", ec="#333333", lw=0.8))

# ---- the E bus (player embeddings) ----------------------------------------------------------------------
BUS = 408
ax.plot([386, BUS], [164, 164], color=BLUE[1], lw=2.0)
ax.plot([BUS, BUS], [164, 560], color=BLUE[1], lw=2.0)
note(414, 182, "E", color=BLUE[1], style="normal", weight="bold", size=8.5)
note(414, 197, "32-d each", color=BLUE[1], style="normal")
for yy in (276, 326):
    ax.add_patch(plt.Circle((BUS, yy), 5, color=BLUE[1]))
ax.plot([200, BUS], [276, 276], color="#444444", lw=1.2)
note(300, 268, "who stands where", ha="center")
ax.plot([200, BUS], [326, 326], color="#444444", lw=1.2)
note(300, 318, "acting player", ha="center")

# ---- input planes ----------------------------------------------------------------------------------
box(438, 40, 186, 58, GREY, "Rules + tactical planes", ["legal actions, reach, geometry"])
px0, pw = 474, 106
stack = [("26 legal masks", RED[0], 34), ("6 geometry", "#d0d0d0", 28), ("8 tactical\nball, zones, reach", GREEN[0], 50),
         ("32 player\nembeddings", BLUE[0], 60), ("32 acting player", YELLOW[0], 48)]
yy = 124
for label, col, hh in stack:
    ax.add_patch(Rectangle((px0, yy), pw, hh, fc=col, ec="#555555", lw=0.9))
    ax.text(px0 + pw / 2, yy + hh / 2, label, fontsize=8, ha="center", va="center", color=INK)
    yy += hh
note(px0 + pw / 2, yy + 12, "104 × 26 × 15", color=INK, style="normal", ha="center")
arrow([(526, 98), (526, 124)])
arrow([(BUS, 276), (474, 276)], color=BLUE[1], lw=1.8)
arrow([(BUS, 326), (474, 326)], color=YELLOW[1], lw=1.8)

# ---- trunk ------------------------------------------------------------------------------------------
box(600, 218, 66, 44, BLUE, None, [])
ax.text(633, 232, "Conv 3×3", fontsize=8.2, fontweight="bold", ha="center", va="center")
ax.text(633, 249, "→ 96 ch", fontsize=8.2, ha="center", va="center")
arrow([(580, 240), (600, 240)])
note(744, 146, "2.05 M of the 2.29 M parameters", ha="center")
box(678, 158, 144, 164, BLUE, "10 × residual block", [])
ax.text(750, 196, "Norm · ReLU · Conv", fontsize=8.2, ha="center", va="center")
ax.add_patch(FancyBboxPatch((707, 206), 86, 20, boxstyle="round,pad=0,rounding_size=6", fc=GREEN[0], ec=GREEN[1], lw=1.4))
ax.text(750, 216, "FiLM(g)", fontsize=8.2, fontweight="bold", ha="center", va="center")
for k, t in enumerate(["Norm · ReLU · Conv", "+ skip connection", "dilation, squeeze-excite"]):
    ax.text(750, 240 + 16 * k, t, fontsize=8.2, ha="center", va="center")
ax.text(750, 300, "96 ch, 26 × 15", fontsize=8, ha="center", va="center", color=SOFT)
arrow([(666, 240), (678, 240)])

# ---- heads ------------------------------------------------------------------------------------------
box(838, 40, 212, 52, BLUE, "Offense formation head", ["receiving: own half, 195 sq. + skip"])
box(838, 98, 212, 52, BLUE, "Defense formation head", ["kicking: own half, 195 sq. + skip"])
box(838, 156, 212, 142, BLUE, "Play head", ["25 action types × 390 squares:", "activate as move / block / …,",
                                             "move to, block, pass to, push to", "+ 32 without a square:",
                                             "end turn / action, block die face,", "yes / no, list options"])
ax.plot([822, 828], [240, 240], color=INK, lw=1.3)
ax.plot([828, 828], [66, 240], color=INK, lw=1.3)
for yy in (66, 124, 226):
    arrow([(828, yy), (838, yy)])
box(838, 306, 212, 52, RED, "Rule mask + softmax", ["→ one engine action"])
ax.plot([1050, 1062], [226, 226], color=INK, lw=1.2)
ax.plot([1062, 1062], [66, 324], color=INK, lw=1.2)
arrow([(1062, 324), (1050, 324)])
ax.plot([1050, 1062], [66, 66], color=INK, lw=1.2)
ax.plot([1050, 1062], [124, 124], color=INK, lw=1.2)
# legal mask, dashed
for seg in [((624, 69), (640, 69)), ((640, 69), (640, 14)), ((640, 14), (1082, 14)), ((1082, 14), (1082, 344))]:
    ax.plot(*zip(*seg), color=RED[1], lw=1.3, ls="--")
ax.add_patch(FancyArrowPatch((1082, 344), (1050, 344), arrowstyle="-|>", mutation_scale=11, color=RED[1], lw=1.3, ls="--"))
note(860, 8, "legal mask for this decision", color=RED[1])

# ---- dugout + context ---------------------------------------------------------------------------
box(422, 380, 156, 64, PURPLE, "Dugout encoder", ["per team: bench + KO", "embeddings → 48-d"])
arrow([(BUS, 410), (422, 410)], color=BLUE[1], lw=1.8)
box(630, 368, 174, 68, GREEN, "Context MLP", ["game ⊕ decision ⊕ dugouts", "→ 128-d vector g"])
arrow([(578, 396), (630, 396)], color=PURPLE[1])
note(604, 386, "own", color=PURPLE[1], style="normal", ha="center")
arrow([(578, 422), (630, 422)], color=PURPLE[1])
note(604, 412, "opp.", color=PURPLE[1], style="normal", ha="center")
arrow([(750, 368), (750, 322)], color=GREEN[1], lw=1.8)
note(760, 345, "g", color=GREEN[1], style="normal", weight="bold", size=8.5)
box(20, 404, 196, 96, GREY, "Game state", ["decision kind, half, turn, score,", "re-rolls, blitz / pass / foul used,",
                                            "dice on the table, weather"])
ax.plot([216, 668], [480, 480], color=INK, lw=1.2)
arrow([(668, 480), (668, 436)])

# ---- NEW: inducement head -----------------------------------------------------------------------------
ax.plot([10, 1090], [516, 516], color=NEW[1], lw=0.9, ls=(0, (2, 3)))
note(20, 530, "Before the game: buying inducements (no board)", color=NEW[1], style="italic", weight="bold", size=8.2)
box(20, 542, 196, 90, GREY, "Pre-game context", ["own and opp. team value;", "free gold, treasury;",
                                                  "re-rolls, apothecary, fans;", "races; prices, limits"])
box(236, 548, 150, 74, GREY, "Stars, mercenaries", ["on offer: player sheets", "→ static encoder", "+ cost, star / merc."])
box(436, 548, 230, 74, NEW, "Inducement head", ["1-layer transformer, d = 64", "over the player embeddings,",
                                                 "candidates and inducement types"])
arrow([(BUS, 560), (436, 560)], color=BLUE[1], lw=1.8)
arrow([(386, 590), (436, 590)])
ax.plot([216, 222], [612, 612], color=INK, lw=1.2)
ax.plot([222, 222], [612, 636], color=INK, lw=1.2)
ax.plot([222, 420], [636, 636], color=INK, lw=1.2)
ax.plot([420, 420], [636, 612], color=INK, lw=1.2)
arrow([(420, 612), (436, 612)])
box(838, 552, 212, 66, RED, "Gold + limit mask", ["→ hire, buy one more,", "or done"])
arrow([(666, 585), (838, 585)])
# one purchase per step: the gold left and what was bought go back into the head
ax.plot([944, 944], [618, 640], color=NEW[1], lw=1.3)
ax.plot([944, 551], [640, 640], color=NEW[1], lw=1.3)
arrow([(551, 640), (551, 622)], color=NEW[1])
note(748, 632, "until done: gold left, bought so far", color=NEW[1], ha="center")

out = os.path.join(HERE, "fig_architecture_v2")
fig.savefig(out + ".pdf")
for name in (out, out + "_2", out + "_3"):
    try:
        fig.savefig(name + ".png", dpi=150)  # an image viewer may hold the file open
        break
    except OSError:
        continue
print("wrote", out + ".pdf", "and", name + ".png")
