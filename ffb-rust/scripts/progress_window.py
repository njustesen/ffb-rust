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
    """Every checkbox item of the backlog: (group, id, status, title, is_sub).

    An item line is `- [x] **R4.2 Title.** text` (or indented, for a lettered sub-item). The
    title is the bold part after the id; when the bold part is only the id, the first words
    of the text stand in.
    """
    items = []
    try:
        for line in BACKLOG.read_text(encoding="utf-8", errors="replace").splitlines():
            m = re.match(r"(\s*)- \[([ x~!])\] \*\*(R\d[\w.]*?)\.?(?:\s+(.*?))?\*\*\s*(.*)", line)
            if not m or m.group(3)[:2] not in GROUPS:
                continue
            title = (m.group(4) or "").strip().rstrip(".:")
            if not title:
                title = re.split(r"(?<=[a-z0-9)])[.:;] ", m.group(5).strip())[0]
            title = title.replace("`", "")
            ident = m.group(3)
            is_sub = bool(m.group(1)) or bool(re.search(r"[a-z]$", ident))
            items.append((ident[:2], ident, m.group(2), title, is_sub))
    except OSError:
        pass
    return items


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


VERDICT_RE = re.compile(r"PARITY: (\d+)/(\d+)")
DIFFER_RE = re.compile(r"(?:REPORTS|EVENTS|STACK): \d+/\d+ games \w+, (\d+) differ")
SKILL_RE = re.compile(r"parity=(\d+)/(\d+) reports=(\d+)/(\d+)")


def read_suite_progress(pattern):
    """Live count of a running suite: (verdicts, reds, newest mtime) over the files matching the
    glob. A mirror / cross / star line holds `PARITY: a/b ... REPORTS: ..., n differ`; a skill
    line `parity=a/b reports=c/d`. Red = a game or a report stream that differs. Plain reads, no
    held handle (a held handle once locked a worker's log)."""
    import glob as _glob
    done = red = 0
    newest = 0.0
    for path in _glob.glob(pattern):
        try:
            with open(path, encoding="utf-8", errors="replace") as f:
                text = f.read()
            newest = max(newest, Path(path).stat().st_mtime)
        except OSError:
            continue
        for line in text.splitlines():
            m = SKILL_RE.search(line)
            if m:
                done += 1
                red += m.group(1) != m.group(2) or m.group(3) != m.group(4)
                continue
            m = VERDICT_RE.search(line)
            if m:
                done += 1
                differ = any(n != "0" for n in DIFFER_RE.findall(line))
                red += m.group(1) != m.group(2) or differ
    return done, red, newest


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
    scroll = [0]  # pixels the backlog list is scrolled by
    running = True
    while running:
        for e in pygame.event.get():
            if e.type == pygame.QUIT or (e.type == pygame.KEYDOWN and e.key == pygame.K_ESCAPE):
                running = False
            elif e.type == pygame.MOUSEWHEEL:
                scroll[0] -= e.y * 44
            elif e.type == pygame.KEYDOWN and e.key in (pygame.K_DOWN, pygame.K_PAGEDOWN):
                scroll[0] += 110 if e.key == pygame.K_DOWN else 330
            elif e.type == pygame.KEYDOWN and e.key in (pygame.K_UP, pygame.K_PAGEUP):
                scroll[0] -= 110 if e.key == pygame.K_UP else 330
        now = time.time()
        if now - loaded > 5:
            loaded = now
            data["backlog"] = read_backlog()
            data["verdicts"] = read_verdicts()
            data["status"] = read_status()
            data["live"] = {row["glob"]: read_suite_progress(row["glob"])
                            for row in data["status"].get("suites", []) if row.get("glob")}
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

        # backlog: every group with its bar, every item under it; the mouse wheel scrolls
        ph = max(320, H - top - 16 - 170)
        items = data["backlog"]
        tot = {"x": 0, "~": 0, " ": 0, "!": 0}
        for it in items:
            tot[it[2]] += 1
        title = f"Backlog: {tot['x']} of {len(items)} items closed, {tot['~']} partly done"
        x, y, w = panel(20, top, col_w, ph, title)
        legend_x = x
        for colour, name in ((GREEN, "closed"), (AMBER, "partly"), (RED, "waits for a decision"), (BAR, "open")):
            pygame.draw.rect(screen, colour, (legend_x, y + 2, 12, 12), border_radius=3)
            screen.blit(small.render(name, True, DIM), (legend_x + 18, y))
            legend_x += 34 + small.size(name)[0]
        list_top, list_h = y + 24, ph - 42 - 24 - 10
        rows = []  # ("group", g) or ("item", item)
        for g in GROUPS:
            rows.append(("group", g))
            rows += [("item", it) for it in items if it[0] == g]
        row_h = 22
        content_h = sum(30 if k == "group" else row_h for k, _ in rows)
        max_scroll = max(0, content_h - list_h)
        scroll[0] = max(0, min(scroll[0], max_scroll))
        clip = pygame.Rect(x, list_top, w, list_h)
        screen.set_clip(clip)
        yy = list_top - scroll[0]
        colour_of = {"x": GREEN, "~": AMBER, "!": RED, " ": BAR}
        for kind, row in rows:
            if kind == "group":
                if yy > list_top - 30 and yy < list_top + list_h:
                    mine = [it for it in items if it[0] == row]
                    done = sum(1 for it in mine if it[2] == "x")
                    screen.blit(mid.render(f"{row}  {GROUPS[row]}", True, TEXT), (x, yy + 4))
                    bw = 120
                    bx = x + w - bw - 54
                    pygame.draw.rect(screen, BAR, (bx, yy + 10, bw, 12), border_radius=4)
                    dx = 0
                    for key in ("x", "~", "!"):
                        seg = int(bw * sum(1 for it in mine if it[2] == key) / max(1, len(mine)))
                        if seg:
                            pygame.draw.rect(screen, colour_of[key], (bx + dx, yy + 10, seg, 12), border_radius=4)
                            dx += seg
                    label = f"{done}/{len(mine)}"
                    screen.blit(font.render(label, True, DIM), (x + w - font.size(label)[0] - 8, yy + 4))
                yy += 30
            else:
                if yy > list_top - row_h and yy < list_top + list_h:
                    _, ident, status, text, is_sub = row
                    ix = x + (34 if is_sub else 14)
                    pygame.draw.rect(screen, colour_of[status], (ix, yy + 5, 11, 11), border_radius=3)
                    if status == " ":
                        pygame.draw.rect(screen, DIM, (ix, yy + 5, 11, 11), width=1, border_radius=3)
                    screen.blit(small.render(ident, True, TEXT if status != "x" else DIM), (ix + 20, yy + 3))
                    tx = ix + 20 + 64
                    screen.blit(font.render(fit(font, text, x + w - tx - 14), True, DIM if status == "x" else TEXT), (tx, yy))
                yy += row_h
        screen.set_clip(None)
        if max_scroll:
            bar_h = max(24, int(list_h * list_h / content_h))
            bar_y = list_top + int((list_h - bar_h) * scroll[0] / max_scroll)
            pygame.draw.rect(screen, BAR, (x + w - 4, bar_y, 4, bar_h), border_radius=2)

        # star cells
        rx = 40 + col_w
        suites = st.get("suites")
        if suites:
            # the sizes the user set: one row per suite, "cells x seeds = games"
            x, y, w = panel(rx, top, col_w, 150, st.get("suites_title", "Parity suites"))
            shown = suites[:5]
            for i, row in enumerate(shown):
                yy = y + i * 20
                screen.blit(font.render(fit(font, str(row.get("name", "")), 90), True, TEXT), (x, yy))
                live = data.get("live", {}).get(row.get("glob")) if row.get("glob") else None
                if live is not None:
                    # live: a bar of verdicts over the suite's size, reds in red, minutes idle
                    done, red, newest = live
                    want = max(1, int(row.get("want", 1)))
                    bx, bw = x + 100, w - 100 - 190
                    pygame.draw.rect(screen, BAR, (bx, yy + 4, bw, 12), border_radius=4)
                    pygame.draw.rect(screen, GREEN, (bx, yy + 4, int(bw * min(done, want) / want), 12), border_radius=4)
                    if red:
                        pygame.draw.rect(screen, RED, (bx, yy + 4, max(3, int(bw * red / want)), 12), border_radius=4)
                    idle = (now - newest) / 60 if newest else None
                    t = f"{done}/{want}" + (f"  {red} red" if red else "")
                    if done < want and idle is not None and idle >= 10:
                        t += f"  idle {int(idle)}m"
                    screen.blit(font.render(t, True, RED if red else TEXT), (x + w - font.size(t)[0], yy))
                else:
                    size = str(row.get("size", ""))
                    screen.blit(font.render(fit(font, size, w - 100 - 70), True, DIM), (x + 100, yy))
                    games = str(row.get("games", ""))
                    screen.blit(font.render(games, True, TEXT), (x + w - font.size(games)[0], yy))
        else:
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
