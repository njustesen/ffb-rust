"""A live window on the finishing campaign (pygame).

    python scripts/progress_window.py

Everything on it is read from disk every few seconds, nothing is typed in by hand except the
status file:
  - docs/FINISH_BACKLOG.md        the checkboxes of the R items, per group
  - the star-seed verdict log     cells judged on 20 seeds, reds
  - git log                       the last commits
  - the status file (JSON)        what is being worked on right now, open questions, cert state

The status file is D:/ffb_scratch/progress_status.json; whoever works the backlog rewrites it.
Close the window with Esc or the close button; it holds no state.
"""
import json
import re
import subprocess
import time
from pathlib import Path

import pygame

REPO = Path(__file__).resolve().parents[1]
BACKLOG = REPO / "docs" / "FINISH_BACKLOG.md"
VERDICTS = Path("D:/ffb_scratch/star_seeds/verdicts.log")
STATUS = Path("D:/ffb_scratch/progress_status.json")
STAR_CELLS = 4012

GROUPS = {
    "R0": "Close what was running",
    "R1": "Measure what suites reach",
    "R2": "Widen the comparison",
    "R3": "Reach the unreached",
    "R4": "Editions as Java dispatches",
    "R5": "Server features",
    "R6": "Replays at rules level",
    "R7": "Unit tests from Java",
    "R8": "Final certification",
}

BG = (18, 20, 26)
PANEL = (30, 33, 42)
TEXT = (226, 228, 234)
DIM = (140, 146, 160)
GREEN = (72, 190, 120)
AMBER = (230, 170, 60)
RED = (225, 85, 85)
BAR = (52, 56, 70)
BLUE = (95, 150, 235)


def read_backlog():
    out = {g: {"x": 0, "~": 0, " ": 0, "!": 0} for g in GROUPS}
    try:
        for line in BACKLOG.read_text(encoding="utf-8", errors="replace").splitlines():
            m = re.match(r"- \[([ x~!])\] \*\*(R\d)", line)
            if m and m.group(2) in out:
                out[m.group(2)][m.group(1)] += 1
    except OSError:
        pass
    return out


def read_verdicts():
    judged = red = 0
    last = ""
    try:
        for line in VERDICTS.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.startswith("ok "):
                judged += 1
            elif line.startswith("RED "):
                judged += 1
                red += 1
            else:
                continue
            last = line.split("|")[0]
        mtime = VERDICTS.stat().st_mtime
    except OSError:
        mtime = 0
    return judged, red, last, mtime


def read_status():
    try:
        return json.loads(STATUS.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def read_commits():
    try:
        out = subprocess.run(["git", "-C", str(REPO), "log", "-7", "--format=%h %cd %s", "--date=format:%H:%M"],
                             capture_output=True, text=True, errors="replace", timeout=10,
                             creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)).stdout
        return out.splitlines()
    except (OSError, subprocess.SubprocessError):
        return []


def fit(font, text, width):
    if font.size(text)[0] <= width:
        return text
    while text and font.size(text + "...")[0] > width:
        text = text[:-1]
    return text + "..."


def wrap(font, text, width, max_lines):
    words, lines, cur = text.split(), [], ""
    for w in words:
        t = (cur + " " + w).strip()
        if font.size(t)[0] <= width:
            cur = t
        else:
            lines.append(cur)
            cur = w
    if cur:
        lines.append(cur)
    if len(lines) > max_lines:
        lines = lines[:max_lines]
        lines[-1] = fit(font, lines[-1] + " ...", width)
    return lines


def main():
    pygame.init()
    screen = pygame.display.set_mode((1120, 760), pygame.RESIZABLE)
    pygame.display.set_caption("FFB-Rust finishing campaign")
    big = pygame.font.SysFont("segoeui", 26, bold=True)
    mid = pygame.font.SysFont("segoeui", 19, bold=True)
    font = pygame.font.SysFont("segoeui", 17)
    small = pygame.font.SysFont("consolas", 14)
    clock = pygame.time.Clock()

    data, loaded, commits_at = {}, 0.0, 0.0
    history = []  # (time, judged) for the rate
    running = True
    while running:
        for e in pygame.event.get():
            if e.type == pygame.QUIT or (e.type == pygame.KEYDOWN and e.key == pygame.K_ESCAPE):
                running = False
        now = time.time()
        if now - loaded > 5:
            loaded = now
            data["backlog"] = read_backlog()
            data["verdicts"] = read_verdicts()
            data["status"] = read_status()
            if now - commits_at > 30 or "commits" not in data:
                commits_at = now
                data["commits"] = read_commits()
            history.append((now, data["verdicts"][0]))
            history[:] = [h for h in history if now - h[0] <= 900]

        W, H = screen.get_size()
        screen.fill(BG)
        st = data.get("status", {})

        def panel(x, y, w, h, title):
            pygame.draw.rect(screen, PANEL, (x, y, w, h), border_radius=8)
            screen.blit(mid.render(title, True, TEXT), (x + 14, y + 10))
            return x + 14, y + 42, w - 28

        # header
        screen.blit(big.render("FFB-Rust finishing campaign", True, TEXT), (20, 14))
        stamp = time.strftime("%a %H:%M:%S")
        screen.blit(font.render(stamp, True, DIM), (W - 20 - font.size(stamp)[0], 22))

        # now
        x, y, w = panel(20, 60, W - 40, 96, "Now")
        for i, line in enumerate(wrap(font, st.get("now", "(no status file yet)"), w, 2)):
            screen.blit(font.render(line, True, TEXT), (x, y + i * 22))
        upd = st.get("updated", "")
        if upd:
            t = "status written " + upd
            screen.blit(small.render(t, True, DIM), (20 + W - 40 - 14 - small.size(t)[0], 70))

        col_w = (W - 60) // 2
        top = 170

        # backlog
        ph = 9 * 34 + 86
        x, y, w = panel(20, top, col_w, ph, "Backlog (docs/FINISH_BACKLOG.md)")
        tot = {"x": 0, "~": 0, " ": 0, "!": 0}
        for i, (g, name) in enumerate(GROUPS.items()):
            c = data["backlog"][g]
            n = sum(c.values())
            for k in tot:
                tot[k] += c[k]
            yy = y + i * 34
            screen.blit(font.render(f"{g}  {name}", True, TEXT), (x, yy))
            bx, bw = x + 270, w - 270 - 70
            pygame.draw.rect(screen, BAR, (bx, yy + 4, bw, 16), border_radius=4)
            if n:
                dx = 0
                for key, colour in (("x", GREEN), ("~", AMBER), ("!", RED)):
                    seg = int(bw * c[key] / n)
                    if seg:
                        pygame.draw.rect(screen, colour, (bx + dx, yy + 4, seg, 16), border_radius=4)
                        dx += seg
            label = f"{c['x']}/{n}"
            screen.blit(font.render(label, True, DIM), (x + w - font.size(label)[0], yy))
        n_all = sum(tot.values())
        summary = f"{tot['x']} of {n_all} items closed, {tot['~']} partly done"
        screen.blit(font.render(summary, True, TEXT), (x, y + 9 * 34 + 6))
        legend_x = x
        for colour, name in ((GREEN, "closed"), (AMBER, "partly"), (RED, "waits for a decision")):
            pygame.draw.rect(screen, colour, (legend_x, y + 9 * 34 + 34, 12, 12), border_radius=3)
            screen.blit(small.render(name, True, DIM), (legend_x + 18, y + 9 * 34 + 32))
            legend_x += 34 + small.size(name)[0]

        # star cells
        rx = 40 + col_w
        x, y, w = panel(rx, top, col_w, 150, "Star cells on 20 seeds")
        judged, red, last, mtime = data["verdicts"]
        pygame.draw.rect(screen, BAR, (x, y, w, 22), border_radius=5)
        pygame.draw.rect(screen, BLUE, (x, y, int(w * min(judged, STAR_CELLS) / STAR_CELLS), 22), border_radius=5)
        pct = f"{judged} / {STAR_CELLS}  ({100 * judged / STAR_CELLS:.0f} %)"
        screen.blit(font.render(pct, True, TEXT), (x, y + 30))
        rate = ""
        if len(history) > 1 and history[-1][0] - history[0][0] > 60:
            per_min = (history[-1][1] - history[0][1]) / ((history[-1][0] - history[0][0]) / 60)
            left = STAR_CELLS - judged
            if per_min > 0.05:
                eta = time.strftime("%H:%M", time.localtime(now + left / per_min * 60))
                rate = f"{per_min:.1f} cells / min, through about {eta}"
            elif left > 0:
                rate = "no new verdict in the last minutes"
        if not rate:
            idle = now - mtime if mtime else 0
            rate = "measuring the rate ..." if idle < 120 else f"last verdict {int(idle // 60)} min ago"
        screen.blit(font.render(rate, True, DIM), (x, y + 54))
        open_reds = st.get("open_reds")
        t = f"{red} red lines in the log" + (f", {open_reds} still open" if open_reds is not None else "")
        screen.blit(font.render(t, True, AMBER if open_reds else TEXT), (x, y + 78))

        # certification
        cy = top + 162
        x, y, w = panel(rx, cy, col_w, 96, "Certification")
        for i, line in enumerate(wrap(font, st.get("cert", "cert14 is the published certification"), w, 2)):
            screen.blit(font.render(line, True, TEXT), (x, y + i * 22))

        # questions
        qy = cy + 108
        qh = top + ph - qy
        x, y, w = panel(rx, qy, col_w, qh, "Waiting for you")
        qs = st.get("questions", [])
        if not qs:
            screen.blit(font.render("nothing", True, DIM), (x, y))
        yy = y
        for q in qs:
            for line in wrap(font, "- " + q, w, 3):
                if yy + 20 > qy + qh - 6:
                    break
                screen.blit(font.render(line, True, AMBER), (x, yy))
                yy += 21
            yy += 4

        # commits
        ly = top + ph + 12
        lh = max(60, H - ly - 16)
        x, y, w = panel(20, ly, W - 40, lh, "Last commits (cert13)")
        for i, line in enumerate(data.get("commits", [])):
            if y + i * 19 + 16 > ly + lh - 4:
                break
            screen.blit(small.render(fit(small, line, w), True, TEXT if i == 0 else DIM), (x, y + i * 19))

        pygame.display.flip()
        clock.tick(4)
    pygame.quit()


if __name__ == "__main__":
    main()
