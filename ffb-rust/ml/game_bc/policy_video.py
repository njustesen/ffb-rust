"""Add the model's action probabilities to a replay video.

    python policy_video.py --video game.mp4 --log-prefix game.policy --out game.policy.mp4

Inputs: the video and its `<video>.frames` (replay position per frame, written by ReplayVideo.java)
and the decision logs `<prefix>.<pid>.jsonl` of serve.py --log-prefix (one per model side; every
line carries the replay position it was decided at). Output: the same video with

  * on the pitch itself, the squares the model considered, tinted by probability, the chosen one
    ringed;
  * a panel below: a small pitch with the probability of every square (summed over action types,
    coloured by the dominant kind of action), the ranked list of actions with their probabilities,
    and a strip with the model's confidence over the whole game.

Between model decisions (dice, the scripted agent's choices) the last decision stays, dimmed.
"""
from __future__ import annotations

import argparse
import glob
import json
import math
import os

import cv2
import imageio_ffmpeg
import matplotlib
import numpy as np
from PIL import Image, ImageDraw, ImageFont

W_SQ, H_SQ = 26, 15
PITCH_X, PITCH_Y, PITCH_CELL = 147, 23, 30          # the pitch inside the client window (landscape layout)
BASE_H = 372                                         # the policy panel
OUTCOME_H = 124                                      # added below it when the model has outcome heads
PANEL_H = BASE_H
WIN_TRACE: list = []                                 # (position in the game 0..1, home win estimate)
BG, CARD, INK, MUTED, FAINT = (16, 18, 22), (26, 29, 35), (236, 238, 242), (150, 156, 166), (58, 63, 73)
HOME, AWAY = (224, 72, 72), (72, 132, 232)
GROUPS = {"move": (86, 180, 233), "block": (230, 159, 0), "ball": (0, 190, 140), "foul": (204, 121, 167),
          "setup": (240, 228, 66), "stop": (150, 156, 166)}
GROUP_NAMES = {"move": "move", "block": "block / blitz / push", "ball": "pass / hand-off", "foul": "foul",
               "setup": "formation", "stop": "end / stay"}
ACTIONS = {   # type -> (label, group)
    "PLACE": ("Place at", "setup"), "SKIP": ("Leave in reserve", "stop"),
    "ACT_MOVE": ("Activate: Move", "move"), "ACT_BLOCK": ("Activate: Block", "block"),
    "ACT_BLITZ": ("Activate: Blitz", "block"), "ACT_PASS": ("Activate: Pass", "ball"),
    "ACT_HANDOFF": ("Activate: Hand-off", "ball"), "ACT_FOUL": ("Activate: Foul", "foul"),
    "MOVE_TO": ("Move to", "move"), "MOVE_SHORT": ("Move to, short route", "move"),
    "BLOCK_TARGET": ("Block", "block"), "PUSH_TO": ("Push to", "block"), "HANDOFF_TO": ("Hand off to", "ball"),
    "FOUL_TARGET": ("Foul", "foul"), "PASS_TO": ("Pass to", "ball"), "END_TURN": ("End turn", "stop"),
    "END_ACTION": ("End this player's action", "stop"), "DIE_SKULL": ("Die: Skull", "block"),
    "DIE_BOTH_DOWN": ("Die: Both Down", "block"), "DIE_PUSH": ("Die: Push", "block"),
    "DIE_STUMBLE": ("Die: Stumble", "block"), "DIE_POW": ("Die: Pow", "block"),
    "FOLLOW": ("Follow up", "block"), "STAY": ("Stay", "stop"),
    "KICK_TO": ("Kick to", "ball"), "ACT_ATTACK": ("Activate: Special attack", "foul"),
    "ACT_SECURE": ("Activate: Secure the Ball", "ball"), "ACT_TTM": ("Activate: Throw Team-Mate", "ball"),
    "ACT_KTM": ("Activate: Kick Team-Mate", "ball"), "ACT_BOMB": ("Activate: Bomb", "foul"),
    "ACT_CONFUSION": ("Activate: Remove Confusion", "stop"), "ACT_FORGO": ("Activate: Forgo", "stop"),
    "ACT_MULTI": ("Activate: Multiple Block", "block"), "ACT_PUNT": ("Activate: Punt", "ball"),
    "ACT_CHOMP": ("Activate: Chomp", "foul"), "SPECIAL_TARGET": ("Special attack on", "foul"),
    "YES": ("Yes", "move"), "NO": ("No", "stop"), "YES_ALT": ("Yes, the other way", "move"),
}
QUESTIONS = {"turn": "Which player acts next, and how?", "move": "Where does this player go?",
             "block_target": "Whom to block?", "block_die": "Which block die?", "push": "Push where?",
             "follow_up": "Follow up?", "handoff_target": "Hand off to whom?", "foul_target": "Foul whom?",
             "pass_target": "Pass to whom?", "reroll": "Use a re-roll?", "skill": "Use the skill?",
             "apothecary": "Use the apothecary?", "argue": "Argue the call?", "receive": "Receive the kick-off?",
             "kick": "Where to kick the ball?", "throw_target": "Throw where?", "touchback": "Who gets the ball?",
             "coin": "Heads?", "bloodlust": "Bite a team-mate?", "intercept": "Try to intercept?",
             "bribe": "Use a bribe?", "choose_player": "Which player?", "apo_choice": "Take the new result?",
             "use_inducement": "Use the inducement?", "buy": "Buy an inducement?"}
ACTIONS.update({f"BUY_{name.upper()}": (f"Buy: {name}", "ball") for name in __import__("gfeatures").BUY})
ACTIONS["BUY_DONE"] = ("Buy nothing more", "stop")
ACTIONS.update({f"PICK_{i}": (f"Option {i + 1}", "ball") for i in range(__import__("gfeatures").K_PICK)})
QUESTIONS["pick"] = "Which of the options?"


def font(size: int, bold: bool = False):
    name = "DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf"
    return ImageFont.truetype(os.path.join(matplotlib.get_data_path(), "fonts", "ttf", name), size)


F_LABEL, F_TITLE, F_ROW, F_SMALL, F_PCT = font(11, True), font(17, True), font(13), font(11), font(13, True)


def load_decisions(prefix: str) -> dict[int, list[dict]]:
    by_pos: dict[int, list[dict]] = {}
    for path in sorted(glob.glob(prefix + ".*.jsonl")):
        with open(path) as f:
            for line in f:
                d = json.loads(line)
                by_pos.setdefault(d["pos"], []).append(d)
    return by_pos


def square_name(x: int, y: int) -> str:
    return f"{chr(ord('A') + y)}{x + 1}"            # row letter A-O (top to bottom), column 1-26 (left to right)


def square_heat(d: dict):
    """Per square: total probability and the group that contributes most of it."""
    total = np.zeros((W_SQ, H_SQ))
    by_group = {g: np.zeros((W_SQ, H_SQ)) for g in GROUPS}
    for t, x, y, p in d["acts"]:
        if x >= 0:
            total[x, y] += p
            by_group[ACTIONS[t][1]][x, y] += p
    return total, by_group


def blend(draw_img: Image.Image, box, color, alpha: float):
    overlay = Image.new("RGBA", (box[2] - box[0], box[3] - box[1]), (*color, int(255 * max(0.0, min(alpha, 1.0)))))
    draw_img.paste(overlay, (box[0], box[1]), overlay)


def draw_panel(d: dict, width: int, held: bool, series, cursor: float) -> Image.Image:
    img = Image.new("RGB", (width, PANEL_H), BG)
    g = ImageDraw.Draw(img)
    team = HOME if d["home"] else AWAY
    acts = sorted(d["acts"], key=lambda a: -a[3])
    top = acts[0][3] if acts else 0.0
    entropy = max(0.0, -sum(p * math.log(p) for *_, p in acts if p > 0))
    chosen = d["chosen"]

    # header
    g.text((24, 14), "MODEL POLICY", font=F_LABEL, fill=MUTED)
    g.rounded_rectangle((24, 32, 24 + 62, 32 + 22), 4, fill=team)
    g.text((24 + 31, 43), "HOME" if d["home"] else "AWAY", font=F_LABEL, fill=(255, 255, 255), anchor="mm")
    question = QUESTIONS.get(d["k"], d["k"])
    if d["k"] == "setup":                                 # the formation heads place one player at a time
        which = {"offense": "Offensive formation", "defense": "Defensive formation"}.get(d.get("formation"), "Formation")
        question = f"{which}: where does the {d.get('label', 'player')} line up?"
    g.text((96, 43), question, font=F_TITLE, fill=INK, anchor="lm")
    note = "between decisions: dice or the scripted agent" if held else "deciding now"
    g.text((width - 24, 20), note, font=F_SMALL, fill=MUTED if held else (120, 220, 150), anchor="rm")
    g.text((width - 24, 43), f"{d['n_legal']} legal actions   top choice {top:.0%}   entropy {entropy:.2f} nats",
           font=F_SMALL, fill=MUTED, anchor="rm")

    # mini pitch
    cell, px, py = 17, 24, 66
    pw, ph = W_SQ * cell, H_SQ * cell
    g.rounded_rectangle((px - 6, py - 6, px + pw + 6, py + ph + 6), 6, fill=CARD)
    g.rectangle((px, py, px + pw, py + ph), fill=(22, 52, 32))
    g.rectangle((px, py, px + cell, py + ph), fill=(54, 34, 36))                       # home end zone
    g.rectangle((px + pw - cell, py, px + pw, py + ph), fill=(30, 40, 62))             # away end zone
    for x in range(1, W_SQ):
        g.line((px + x * cell, py, px + x * cell, py + ph), fill=(30, 64, 42), width=1)
    for y in range(1, H_SQ):
        g.line((px, py + y * cell, px + pw, py + y * cell), fill=(30, 64, 42), width=1)
    g.line((px + 13 * cell, py, px + 13 * cell, py + ph), fill=(110, 150, 120), width=1)
    for y in (4, 11):
        g.line((px, py + y * cell, px + pw, py + y * cell), fill=(60, 100, 72), width=1)
    total, by_group = square_heat(d)
    peak = total.max()
    if peak > 0:
        for x, y in zip(*np.nonzero(total)):
            group = max(GROUPS, key=lambda k: by_group[k][x, y])
            a = 0.25 + 0.75 * math.sqrt(total[x, y] / peak)
            blend(img, (px + x * cell + 1, py + y * cell + 1, px + (x + 1) * cell, py + (y + 1) * cell), GROUPS[group], a)
    g = ImageDraw.Draw(img)
    for i, (x, y, is_home) in enumerate(d["players"]):
        if x < 0:
            continue
        cx, cy = px + x * cell + cell // 2, py + y * cell + cell // 2
        g.ellipse((cx - 5, cy - 5, cx + 5, cy + 5), fill=HOME if is_home else AWAY, outline=(10, 12, 14))
        if i == d.get("acting"):
            g.ellipse((cx - 7, cy - 7, cx + 7, cy + 7), outline=(255, 255, 255), width=2)
    if d.get("ball"):
        cx, cy = px + d["ball"][0] * cell + cell // 2, py + d["ball"][1] * cell + cell // 2
        g.ellipse((cx - 3, cy - 3, cx + 3, cy + 3), fill=(255, 221, 87), outline=(60, 50, 10))
    if "x" in chosen:
        x, y = chosen["x"], chosen["y"]
        g.rectangle((px + x * cell, py + y * cell, px + (x + 1) * cell, py + (y + 1) * cell), outline=(255, 255, 255), width=2)
    lx = px
    present = {ACTIONS[a[0]][1] for a in d["acts"]}
    for name, color in GROUPS.items():
        if name not in present:                           # only the kinds of action on offer now
            continue
        g.rectangle((lx, py + ph + 14, lx + 10, py + ph + 24), fill=color)
        g.text((lx + 15, py + ph + 19), GROUP_NAMES[name], font=F_SMALL, fill=MUTED, anchor="lm")
        lx += 15 + int(g.textlength(GROUP_NAMES[name], font=F_SMALL)) + 16

    # ranked actions
    rx, ry, rows = px + pw + 34, 66, 8
    label_w, bar_x = 208, rx + 214
    bar_w = width - 24 - 52 - bar_x
    shown = acts[:rows - 1] if len(acts) > rows else acts
    rest = acts[len(shown):]
    for i, (t, x, y, p) in enumerate(shown):
        label, group = ACTIONS[t]
        text = label if x < 0 else f"{label} {square_name(x, y)}"
        is_chosen = chosen.get("type") == t and chosen.get("x", -1) == x and chosen.get("y", -1) == y
        cy = ry + i * 27 + 11
        if is_chosen:
            g.rounded_rectangle((rx - 8, cy - 12, width - 18, cy + 12), 4, fill=CARD)
            g.polygon([(rx - 2, cy - 5), (rx + 5, cy), (rx - 2, cy + 5)], fill=(255, 255, 255))
        g.text((rx + 12, cy), text[:30], font=F_ROW, fill=INK if is_chosen else (200, 204, 212), anchor="lm")
        g.rounded_rectangle((bar_x, cy - 6, bar_x + bar_w, cy + 6), 3, fill=FAINT)
        if p > 0:
            g.rounded_rectangle((bar_x, cy - 6, bar_x + max(3, int(bar_w * p)), cy + 6), 3, fill=GROUPS[group])
        g.text((width - 24, cy), f"{p:.0%}" if p >= 0.01 else "<1%", font=F_PCT, fill=INK if is_chosen else MUTED, anchor="rm")
    if rest:
        cy = ry + len(shown) * 27 + 11
        others = d["n_legal"] - len(shown)
        g.text((rx + 12, cy), f"{others} other actions", font=F_ROW, fill=MUTED, anchor="lm")
        g.rounded_rectangle((bar_x, cy - 6, bar_x + bar_w, cy + 6), 3, fill=FAINT)
        p = max(0.0, 1.0 - sum(a[3] for a in shown))
        g.rounded_rectangle((bar_x, cy - 6, bar_x + max(3, int(bar_w * p)), cy + 6), 3, fill=(110, 116, 128))
        g.text((width - 24, cy), f"{p:.0%}", font=F_PCT, fill=MUTED, anchor="rm")
    _ = label_w

    # outcome heads (a model trained with them): match, half and drive, from the home team's side
    if d.get("values"):
        oy = BASE_H
        g.line((24, oy, width - 24, oy), fill=FAINT, width=1)
        g.text((24, oy + 14), "OUTCOME ESTIMATE", font=F_LABEL, fill=MUTED, anchor="lm")
        # short labels: three of them share one bar width
        titles = (("Match", "Home wins", "draw", "Away"), ("This half", "Home ahead", "level", "Away"),
                  ("This drive", "Home scores", "nobody", "Away"))
        col_w = (width - 48 - 2 * 28) // 3
        for i, (title, home_txt, mid_txt, away_txt) in enumerate(titles):
            worse, level, better = d["values"][i]
            home_p, away_p = (better, worse) if d["home"] else (worse, better)
            x0, y0 = 24 + i * (col_w + 28), oy + 30
            g.text((x0, y0 + 8), title, font=F_ROW, fill=INK, anchor="lm")
            bx, by, bw, bh = x0 + 84, y0, col_w - 84, 16
            a, b = int(bw * home_p), int(bw * (home_p + level))
            g.rectangle((bx, by, bx + a, by + bh), fill=HOME)
            g.rectangle((bx + a, by, bx + b, by + bh), fill=(110, 116, 128))
            g.rectangle((bx + b, by, bx + bw, by + bh), fill=AWAY)
            g.text((bx, by + bh + 12), f"{home_txt} {home_p:.0%}", font=F_SMALL, fill=HOME, anchor="lm")
            g.text((bx + bw // 2, by + bh + 12), f"{mid_txt} {level:.0%}", font=F_SMALL, fill=MUTED, anchor="mm")
            g.text((bx + bw, by + bh + 12), f"{away_txt} {away_p:.0%}", font=F_SMALL, fill=AWAY, anchor="rm")
        # the home team's match-win estimate over the whole game
        tx, ty, tw, th = 24 + 150, oy + 76, width - 48 - 150, 34
        g.text((24, ty + th // 2), "Home win estimate", font=F_SMALL, fill=MUTED, anchor="lm")
        g.rectangle((tx, ty, tx + tw, ty + th), fill=CARD)
        g.line((tx, ty + th // 2, tx + tw, ty + th // 2), fill=FAINT, width=1)
        pts = [(tx + int(f * tw), ty + th - 1 - int(p * (th - 2))) for f, p in WIN_TRACE]
        if len(pts) > 1:
            g.line(pts, fill=(236, 238, 242), width=1)
        cx = tx + int(cursor * tw)
        g.line((cx, ty - 2, cx, ty + th + 2), fill=(255, 255, 255), width=2)

    # confidence over the game
    sx, sy, sw, sh = rx, BASE_H - 44, width - 24 - rx, 28
    g.text((sx, sy - 12), "confidence in the chosen action, whole game", font=F_SMALL, fill=MUTED, anchor="lm")
    g.rectangle((sx, sy, sx + sw, sy + sh), fill=CARD)
    for frac, p, is_home in series:
        x = sx + int(frac * sw)
        g.line((x, sy + sh - 1, x, sy + sh - 1 - int(p * (sh - 2))), fill=HOME if is_home else AWAY, width=1)
    cx = sx + int(cursor * sw)
    g.line((cx, sy - 3, cx, sy + sh + 3), fill=(255, 255, 255), width=2)

    if held:
        img = Image.blend(img, Image.new("RGB", img.size, BG), 0.45)
    return img


def overlay_pitch(frame: Image.Image, d: dict):
    """Tint the considered squares on the client's own pitch and ring the chosen one."""
    total, by_group = square_heat(d)
    peak = total.max()
    if peak <= 0:
        return
    for x, y in zip(*np.nonzero(total)):
        if total[x, y] < 0.01:
            continue
        group = max(GROUPS, key=lambda k: by_group[k][x, y])
        x0, y0 = PITCH_X + x * PITCH_CELL, PITCH_Y + y * PITCH_CELL
        blend(frame, (x0 + 1, y0 + 1, x0 + PITCH_CELL - 1, y0 + PITCH_CELL - 1), GROUPS[group],
              0.12 + 0.43 * math.sqrt(total[x, y] / peak))
    chosen = d["chosen"]
    if "x" in chosen:
        g = ImageDraw.Draw(frame)
        x0, y0 = PITCH_X + chosen["x"] * PITCH_CELL, PITCH_Y + chosen["y"] * PITCH_CELL
        g.rectangle((x0, y0, x0 + PITCH_CELL - 1, y0 + PITCH_CELL - 1), outline=(255, 255, 255), width=2)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--video", required=True)
    ap.add_argument("--log-prefix", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--no-pitch-overlay", action="store_true")
    ap.add_argument("--hold", type=int, default=5, help="least number of frames a decision stays on screen")
    args = ap.parse_args()

    with open(args.video + ".frames") as f:
        positions = [int(line) for line in f if line.strip()]
    by_pos = load_decisions(args.log_prefix)
    if not by_pos:
        raise SystemExit(f"no decisions in {args.log_prefix}.*.jsonl")
    last_pos = max(max(positions), max(by_pos))
    series = [(pos / max(last_pos, 1), d["chosen"].get("p", 0.0), d["home"]) for pos in sorted(by_pos) for d in by_pos[pos]]
    global PANEL_H
    for pos in sorted(by_pos):
        for d in by_pos[pos]:
            if d.get("values"):
                worse, _, better = d["values"][0]
                WIN_TRACE.append((pos / max(last_pos, 1), better if d["home"] else worse))
    if WIN_TRACE:
        PANEL_H = BASE_H + OUTCOME_H

    cap = cv2.VideoCapture(args.video)
    width, height = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH)), int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
    fps = cap.get(cv2.CAP_PROP_FPS) or 10
    writer = imageio_ffmpeg.write_frames(args.out, (width, height + PANEL_H), fps=fps, codec="libx264",
                                         pix_fmt_in="rgb24", pix_fmt_out="yuv420p", quality=7, macro_block_size=2)
    writer.send(None)

    # frames that share a replay position form a run; several decisions at one position share it
    runs, start = {}, 0
    for i in range(1, len(positions) + 1):
        if i == len(positions) or positions[i] != positions[start]:
            for j in range(start, i):
                runs[j] = (j - start, i - start)
            start = i
    current, cache, n, written = None, {}, 0, 0
    frame_map = []
    blank = Image.new("RGB", (width, PANEL_H), BG)
    ImageDraw.Draw(blank).text((24, 14), "MODEL POLICY", font=F_LABEL, fill=MUTED)
    ImageDraw.Draw(blank).text((24, 43), "waiting for the first model decision (pre-game, kick-off)", font=F_TITLE,
                               fill=MUTED, anchor="lm")

    def emit(raw: Image.Image, decision, held: bool, pos: int):
        nonlocal written
        frame = raw.copy()
        if decision is None:
            panel = blank
        else:
            if not held and not args.no_pitch_overlay:
                overlay_pitch(frame, decision)
            key = (id(decision), held, int(pos / max(last_pos, 1) * 400))
            if key not in cache:
                if len(cache) > 64:
                    cache.clear()
                cache[key] = draw_panel(decision, width, held, series, pos / max(last_pos, 1))
            panel = cache[key]
        out = Image.new("RGB", (width, height + PANEL_H), BG)
        out.paste(frame, (0, 0))
        out.paste(panel, (0, height))
        writer.send(np.asarray(out).tobytes())
        written += 1

    while True:
        ok, bgr = cap.read()
        if not ok or n >= len(positions):
            break
        pos = positions[n]
        frame_map.append(written)
        here = by_pos.get(pos)
        raw = Image.fromarray(cv2.cvtColor(bgr, cv2.COLOR_BGR2RGB))
        if not here:
            emit(raw, current, True, pos)
        else:
            # every decision made at this replay position gets at least `hold` frames: the run of
            # video frames at the position is stretched by repeating its last frame
            k, length = runs[n]
            slots = max(length, len(here) * args.hold)
            mine = [k] if k < length - 1 else range(length - 1, slots)
            for s in mine:
                current = here[min(len(here) - 1, s * len(here) // slots)]
                emit(raw, current, False, pos)
        n += 1
    writer.close()
    cap.release()
    # input frame -> first output frame, so sounds timed on the input can be placed (sound_mix.py)
    with open(args.out + ".framemap", "w") as f:
        f.write("\n".join(map(str, frame_map)) + "\n")
    print(f"{args.out}: {written} frames from {n}, {sum(len(v) for v in by_pos.values())} model decisions")


if __name__ == "__main__":
    main()
