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
import os
import re
import subprocess
import time
from pathlib import Path

import pygame

import sys
PNG_OUT = sys.argv[sys.argv.index("--png") + 1] if "--png" in sys.argv else None

REPO = Path(__file__).resolve().parents[1]
BACKLOG = REPO / "docs" / "FINISH_BACKLOG.md"
# §U (user 12-13: the next backlog after §R), shown under the R groups
BACKLOGS = (BACKLOG, REPO / "docs" / "UPSTREAM_BACKLOG.md")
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
    "R9": "Off-policy BC set",
    "U0": "Strict gates and records",
    "U1": "Upstream merge, server revisions",
    "U2": "BB2025 replays on the head",
    "U3": "BB2020 and BB2016 replays",
    "U4": "One census over all evidence",
    "U5": "Off-policy sets",
    "U6": "The comparison and the 1:1 rule",
    "U8": "Certification on the head",
    "U9": "Last gaps, cert41, clean-up, soak",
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
WORK = (44, 58, 88)  # shaded work periods: a dim blue band, recessive behind the data


def read_backlog():
    """Every checkbox item of the backlog: (group, id, status, title, is_sub).

    An item line is `- [x] **R4.2 Title.** text` (or indented, for a lettered sub-item). The
    title is the bold part after the id; when the bold part is only the id, the first words
    of the text stand in.
    """
    items = []
    for path in BACKLOGS:
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for line in text.splitlines():
            m = re.match(r"(\s*)- \[([ x~!])\] \*\*([RU]\d[\w.]*?)\.?(?:\s+(.*?))?\*\*\s*(.*)", line)
            if not m or m.group(3)[:2] not in GROUPS:
                continue
            title = (m.group(4) or "").strip().rstrip(".:,")
            if not title:
                title = re.split(r"(?<=[a-z0-9)])[.:;] ", m.group(5).strip())[0]
            title = title.replace("`", "")
            ident = m.group(3)
            is_sub = bool(m.group(1)) or bool(re.search(r"[a-z]$", ident))
            items.append((ident[:2], ident, m.group(2), title, is_sub))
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
FOLLOW_RE = re.compile(r"^\d+ (EQUAL|DIFF) sync ")
GUI_EXIT_RE = re.compile(r"^\[[^\]]*\] \S+ \S+ exit (-?\d+)")


def read_suite_progress(pattern):
    """Live count of a running suite: (verdicts, reds, newest mtime) over the files matching the
    glob. A mirror / cross / star line holds `PARITY: a/b ... REPORTS: ..., n differ`; a skill
    line `parity=a/b reports=c/d`. Red = a game or a report stream that differs. Plain reads, no
    held handle (a held handle once locked a worker's log)."""
    import glob as _glob
    done = red = 0
    newest = 0.0
    for path in _glob.glob(pattern):
        if path.endswith((".status.json", ".ffbr", ".states")):
            # replay check (R8.1 model level): one status file per processed replay; a download
            # (U3.1): one .ffbr per kept replay; the model-level replay run (U8.1): one .states
            # per replay (never read: they are large)
            done += 1
            try:
                newest = max(newest, Path(path).stat().st_mtime)
            except OSError:
                pass
            continue
        try:
            with open(path, encoding="utf-8", errors="replace") as f:
                text = f.read()
            newest = max(newest, Path(path).stat().st_mtime)
        except OSError:
            continue
        for line in text.splitlines():
            # view suites (view_suite.py summary.txt: OK / BAD per job) and the BC set (bc_set.py)
            if line.startswith(("OK ", "BAD ", "bc GREEN", "bc RED")):
                done += 1
                red += line.startswith(("BAD ", "bc RED"))
                continue
            # gui_check chain log: one "[time] <revision> <mode> exit <code>" line per mode run
            m = GUI_EXIT_RE.search(line)
            if m:
                done += 1
                red += m.group(1) != "0"
                continue
            # replay suite (replay_suite.py verdict.txt): one VERDICT line for the whole suite
            if line.startswith("VERDICT "):
                done += 1
                red += not line.startswith("VERDICT GREEN")
                continue
            # replay follower (refollow_set.py <set>_w*.log): one "<id> EQUAL|DIFF sync ..." line
            # per replay; red = not followed to the final whistle (a stop, not a failure)
            if FOLLOW_RE.match(line):
                done += 1
                red += "END game finished" not in line
                continue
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


_REPLAY_CACHE = {}  # (java path, rust path) -> ((rust mtime, rust size), verdict)


def read_replay_set(spec):
    """A model-level replay run in progress (status row "replay_strip": {"name", "java", "rust"}):
    one verdict per replay of the Java side's out dir. A replay is done when the Rust side has
    written its <id>.status.json (the tool writes it last); it is "same" when its .states (one
    sha256 per model sync) is byte-identical to Java's. The .actions are left to
    replay_parity_check.py (several MB each). Verdicts are cached per Rust file (mtime, size)."""
    import glob as _glob
    java, rust = spec.get("java", ""), spec.get("rust", "")
    same = differ = pending = 0
    for jp in _glob.glob(java + "/*.states"):
        rid = os.path.basename(jp)[:-len(".states")]
        rp = rust + "/" + rid + ".states"
        try:
            st = os.stat(rust + "/" + rid + ".status.json")
            rs = os.stat(rp)
        except OSError:
            pending += 1
            continue
        key = (jp, rp)
        stamp = (rs.st_mtime, rs.st_size, st.st_mtime)
        hit = _REPLAY_CACHE.get(key)
        if hit is None or hit[0] != stamp:
            try:
                with open(jp, "rb") as a, open(rp, "rb") as b:
                    ok = a.read() == b.read()
            except OSError:
                pending += 1
                continue
            hit = (stamp, ok)
            _REPLAY_CACHE[key] = hit
        if hit[1]:
            same += 1
        else:
            differ += 1
    return {"name": spec.get("name", ""), "same": same, "differ": differ, "pending": pending}


FOLLOW_LOG = Path("D:/ffb_scratch/follow40.log")
FOLLOW_BASE = Path("D:/ffb_scratch/follow40_base.log")
TAPES_LOG = Path("D:/ffb_scratch/tapes40.log")
REPLAYS = 40


def read_follow(path):
    """R6.1 follower log, one line per replay: {id: (decisions, share of the replay reached,
    reached the final whistle)}. A line reads `<id> EQUAL sync n | END game finished at sync a of
    b | decisions d ...` or `<id> EQUAL sync n | NO_MATCH sync s (...) ... | decisions d {...} |
    t replay syncs`."""
    out = {}
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return out
    for line in text.splitlines():
        m = re.match(r"(\d{7}) ", line)
        d = re.search(r"\| decisions (\d+)", line)
        if not m or not d:
            continue
        whistle = "END game finished" in line
        total = re.search(r"\| (\d+) replay syncs", line) or re.search(r"at sync \d+ of (\d+)", line)
        stop = re.search(r"NO_MATCH sync (\d+)", line)
        share = 1.0 if whistle else (int(stop.group(1)) / int(total.group(1)) if stop and total else 0.0)
        out[m.group(1)] = (int(d.group(1)), min(1.0, share), whistle)
    return out


WHISTLE_HISTORY = Path("D:/ffb_scratch/whistle_history.json")
DECISIONS_HISTORY = Path("D:/ffb_scratch/decisions_history.json")

# The full BB2025 set (R6.1g): the 791 replays that had not reached the final whistle on 12-12
# (the other 1,241 of the 2,032 followed did). The plots show this set: a fix anywhere in it
# moves them, where the 40 above only move when a fix lands in one of those 40 (user, 12-13).
FULL_LOG = Path("D:/ffb_scratch/stops25.log")
FULL_SET = 791
def read_finished_elsewhere():
    """(replays followed on 12-12 outside the 791, of them to the final whistle), from the
    chunk logs bb25_c01..c11 (the full BB2025 pass the 791 were cut from)."""
    stopped = set()
    try:
        for l in Path("D:/ffb_scratch/stops25.txt").read_text(encoding="utf-8").splitlines():
            if l.strip():
                stopped.add(Path(l.strip()).stem)
    except OSError:
        return 0, 0
    res = {}
    for p in sorted(Path("D:/ffb_scratch").glob("bb25_c[0-9][0-9].log")):
        for rid, v in read_follow(p).items():
            res[rid] = v[2]
    out = [w for rid, w in res.items() if rid not in stopped]
    return len(out), sum(out)


def FULL_SAVED_LOG():
    """The newest saved full run (stops25_before_<tag>.log, copied before each new run)."""
    saved = sorted(Path("D:/ffb_scratch").glob("stops25_before_*.log"), key=lambda p: p.stat().st_mtime)
    return saved[-1] if saved else FULL_LOG


WHISTLE_FULL_HISTORY = Path("D:/ffb_scratch/whistle791_history.json")
DECISIONS_FULL_HISTORY = Path("D:/ffb_scratch/decisions791_history.json")


def read_history(path, base, base_mtime, value):
    """[(epoch seconds, value)] of every green re-follow, from a JSON list of ["Y-m-d H:M", v].
    Seeded from the R6.1 commit messages; a newer follow40_base.log (save_base40 after a green
    run) adds a point with value(base)."""
    try:
        rows = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        rows = []
    points = [(time.mktime(time.strptime(t, "%Y-%m-%d %H:%M")), n) for t, n in rows]
    if base and base_mtime and (not points or base_mtime > points[-1][0] + 60):
        n = value(base)
        rows.append([time.strftime("%Y-%m-%d %H:%M", time.localtime(base_mtime)), n])
        points.append((base_mtime, n))
        try:
            path.write_text(json.dumps(rows, indent=1), encoding="utf-8")
        except OSError:
            pass
    return points


WORK_PERIODS = Path("D:/ffb_scratch/work_periods.json")
TRANSCRIPTS = Path.home() / ".claude" / "projects" / "C--Users-Admin-niels-ffb-rust"


def refresh_work_periods(since):
    """Re-extract Claude's work periods from the session transcripts in the background
    (scripts/work_periods.py); the window reads the JSON it leaves."""
    files = [str(p) for p in TRANSCRIPTS.glob("*.jsonl") if p.stat().st_mtime >= since]
    if not files:
        return
    subprocess.Popen([sys.executable, "-I", str(REPO / "scripts" / "work_periods.py"), *files,
                      "--since", time.strftime("%Y-%m-%d %H:%M", time.localtime(since)), "--out", str(WORK_PERIODS)],
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                     creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))


def read_work_periods():
    try:
        return json.loads(WORK_PERIODS.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return []


def read_tapes(path=None):
    """Tape checks of the last re-follow, per engine: {"java": (ok, bad), "rust": (ok, bad)}.
    The log has a '=== java' section, then '=== rust'."""
    out = {"java": [0, 0], "rust": [0, 0]}
    try:
        text = (path or TAPES_LOG).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return {k: tuple(v) for k, v in out.items()}
    side = "java"
    for l in text.splitlines():
        if l.startswith("=== "):
            side = "rust" if "rust" in l else "java"
        elif l.startswith("OK ") and "commands" in l:
            out[side][0] += 1
        elif l.startswith("DIVERGED"):
            out[side][1] += 1
    return {k: tuple(v) for k, v in out.items()}


def file_mtime(path):
    try:
        return path.stat().st_mtime
    except OSError:
        return 0.0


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
    # --size WxH: render at another size (to check a --png the way a larger window draws it)
    size = tuple(int(v) for v in sys.argv[sys.argv.index("--size") + 1].split("x")) if "--size" in sys.argv else (1200, 860)
    screen = pygame.display.set_mode(size, pygame.RESIZABLE)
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
                print(time.strftime("%H:%M:%S"), "window closed by", pygame.event.event_name(e.type), flush=True)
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
            data["base"] = read_follow(FOLLOW_BASE)
            data["whistle"] = read_history(WHISTLE_HISTORY, data["base"], file_mtime(FOLLOW_BASE),
                                           lambda b: sum(1 for v in b.values() if v[2]))
            data["decisions"] = read_history(DECISIONS_HISTORY, data["base"], file_mtime(FOLLOW_BASE),
                                        lambda b: sum(v[0] for v in b.values()))
            # the full set: a finished run (all 791 lines) adds a point; a run in progress is the
            # hollow dot
            full = read_follow(FULL_LOG)
            full_done = len(full) >= FULL_SET
            data["full"] = full
            data["full_running"] = not full_done and now - file_mtime(FULL_LOG) < 900
            data["whistle_full"] = read_history(WHISTLE_FULL_HISTORY, full if full_done else None,
                                                file_mtime(FULL_LOG), lambda b: sum(1 for v in b.values() if v[2]))
            data["decisions_full"] = read_history(DECISIONS_FULL_HISTORY, full if full_done else None,
                                                  file_mtime(FULL_LOG), lambda b: sum(v[0] for v in b.values()))
            data["work"] = read_work_periods()
            first = min([p[0] for k in ("whistle_full", "decisions_full") for p in data[k]], default=0)
            if first and now - data.get("work_at", 0) > 600 and not PNG_OUT:
                data["work_at"] = now
                refresh_work_periods(first)
            data["follow"] = read_follow(FOLLOW_LOG)
            data["tapes"] = read_tapes()
            data["tapes_full"] = read_tapes(Path("D:/ffb_scratch/tapes_stops25.log"))
            data["follow_mtime"] = max(file_mtime(FOLLOW_LOG), file_mtime(TAPES_LOG))
            data["live"] = {row["glob"]: read_suite_progress(row["glob"])
                            for row in data["status"].get("suites", []) if row.get("glob")}
            data["replay_strip"] = [read_replay_set(s) for s in data["status"].get("replay_strip", [])]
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
        ph = max(320, H - top - 16 - 230)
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
            mine = [it for it in items if it[0] == g]
            # A top-level item with its lettered sub-items; closed blocks are hidden (user, 12-11).
            blocks = []
            for it in mine:
                if it[4] and blocks:
                    blocks[-1].append(it)
                else:
                    blocks.append([it])
            shown = [b for b in blocks if not all(it[2] == "x" for it in b)]
            if not shown:
                continue
            rows.append(("group", g))
            rows += [("item", it) for b in shown for it in b]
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
        if suites is not None:
            # An empty list is "no suite running": the title says so, never the old star log.
            # the sizes the user set: one row per suite, "cells x seeds = games"
            # up to 16 rows (12-22: the clean run has 15 parts; at 10 the BC set fell off the end)
            shown = suites[:16]
            suites_h = 50 + 20 * len(shown) if suites else 44
            x, y, w = panel(rx, top, col_w, suites_h, st.get("suites_title", "Parity suites"))
            for i, row in enumerate(shown):
                yy = y + i * 20
                # 12-22: names to 205 px (the user could not read "FUMBBL replays 2,224" at 150)
                screen.blit(font.render(fit(font, str(row.get("name", "")), 205), True, TEXT), (x, yy))
                live = data.get("live", {}).get(row.get("glob")) if row.get("glob") else None
                if live is not None:
                    # live: a bar of verdicts over the suite's size, reds in red, minutes idle
                    done, red, newest = live
                    want = max(1, int(row.get("want", 1)))
                    bx, bw = x + 212, w - 212 - 175
                    pygame.draw.rect(screen, BAR, (bx, yy + 4, bw, 12), border_radius=4)
                    pygame.draw.rect(screen, GREEN, (bx, yy + 4, int(bw * min(done, want) / want), 12), border_radius=4)
                    # status-row options (12-15): "red_word" names what a red is for this row
                    # (e.g. "stopped" for the replay follower, whose reds are stops, not
                    # failures) and draws it amber; "fixed" = reds already fixed on the head, so
                    # the open count is red - fixed
                    word = row.get("red_word", "red")
                    colour = AMBER if "red_word" in row else RED
                    fixed = min(red, int(row.get("fixed", 0)))
                    open_ = red - fixed
                    if red:
                        pygame.draw.rect(screen, colour, (bx, yy + 4, max(3, int(bw * red / want)), 12), border_radius=4)
                    idle = (now - newest) / 60 if newest else None
                    t = f"{done}/{want}"
                    if red:
                        t += f"  {red} {word}" + (f", {fixed} fixed" if fixed else "")
                    if done < want and idle is not None and idle >= 10:
                        t += f"  idle {int(idle)}m"
                    tcol = (colour if open_ else GREEN) if red else TEXT
                    screen.blit(font.render(t, True, tcol), (x + w - font.size(t)[0], yy))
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

        # FUMBBL replays (R6.1): the 791 of the last finished full run as one strip, sorted by how
        # far each got (green = final whistle, amber = the share of its syncs reached); the 40-set
        # regression check as a line of text under it
        ry = top + (suites_h + 12 if suites else (162 if suites is None else 56))
        # the R6.1 strip is history (the 12-12 full run); live run rows take its place when the
        # column is too short for both (certification 108 + questions >= 70 below it)
        show_r61 = ry + 162 + 108 + 70 <= top + ph
        strip = data.get("replay_strip") or []
        if show_r61 and strip:
            # 12-22 (user: "make the wide bar chart show the current replay progress"): the
            # model-level replay run in progress, one column per replay: green = states identical
            # to Java's, red = differ, grey = not run yet; one segment per set
            n_all = sum(s["same"] + s["differ"] + s["pending"] for s in strip)
            n_same = sum(s["same"] for s in strip)
            n_diff = sum(s["differ"] for s in strip)
            x, y, w = panel(rx, ry, col_w, 150, "FUMBBL replays at model level, Rust vs Java (live)")
            t = f"{n_same:,} of {n_all:,} replays identical to Java" + (f", {n_diff} differ" if n_diff else "")
            screen.blit(mid.render(fit(mid, t, w), True, RED if n_diff else TEXT), (x, y - 6))
            ch = 34
            pygame.draw.rect(screen, BAR, (x, y + 22, w, ch), border_radius=3)
            cw = w / max(1, n_all)
            i = 0
            labels = []
            for s in strip:
                start = i
                for colour, k in ((GREEN, s["same"]), (RED, s["differ"])):
                    if k:
                        pygame.draw.rect(screen, colour, (int(x + i * cw), y + 22, max(1, int(k * cw + 0.999)), ch))
                    i += k
                i += s["pending"]
                if start:
                    pygame.draw.line(screen, TEXT, (int(x + start * cw), y + 18), (int(x + start * cw), y + 22 + ch + 4), 2)
                total = s["same"] + s["differ"] + s["pending"]
                labels.append(f"{s['name']}: {s['same']}/{total} same" + (f", {s['differ']} differ" if s["differ"] else ""))
            screen.blit(font.render(fit(font, "   |   ".join(labels), w), True, TEXT), (x, y + 62))
            screen.blit(font.render(fit(font, "green = every model sync identical to Java;  grey = not run yet;  actions are checked at the end",
                                        w), True, DIM), (x, y + 84))
            x, y, w = rx + 14, -10000, col_w - 28  # the history strip below is drawn off screen
        elif show_r61:
            x, y, w = panel(rx, ry, col_w, 150, "History 12-12: Java follower, 791 replays (not re-run)")
        else:
            x, y, w = rx + 14, -10000, col_w - 28  # drawn off screen
        full_pts = data.get("whistle_full", [])
        full_now = data.get("full", {})
        shown = full_now if len(full_now) >= FULL_SET else data.get("full_last", {})
        if len(full_now) >= FULL_SET:
            data["full_last"] = full_now
        if not shown:
            # the run in progress overwrote the log: the last saved full run stands in
            shown = data.setdefault("full_saved", read_follow(FULL_SAVED_LOG()))
        b_end = sum(1 for v in shown.values() if v[2])
        b_dec = sum(v[0] for v in shown.values())
        if "elsewhere" not in data:
            data["elsewhere"] = read_finished_elsewhere()
        n_else, w_else = data["elsewhere"]
        t = f"all BB2025: {w_else + b_end:,}/{n_else + FULL_SET:,} to the final whistle"
        screen.blit(mid.render(fit(mid, t, w), True, TEXT), (x, y - 6))
        shares = sorted((1.0 if v[2] else v[1] for v in shown.values()), reverse=True)
        if shares:
            ch = 34
            pygame.draw.rect(screen, BAR, (x, y + 22, w, ch), border_radius=3)
            cw = w / FULL_SET
            for i, s in enumerate(shares):
                fh = max(1, int(ch * s))
                pygame.draw.rect(screen, GREEN if s >= 1.0 else AMBER,
                                 (int(x + i * cw), y + 22 + ch - fh, max(1, int(cw + 0.999)), fh))
        base, live = data.get("base", {}), data.get("follow", {})
        tapes = data.get("tapes", {"java": (0, 0), "rust": (0, 0)})
        tapes_ok = tapes["java"][0] + tapes["rust"][0]
        tapes_bad = tapes["java"][1] + tapes["rust"][1]
        refollowing = live and (len(live) < REPLAYS or tapes_ok + tapes_bad < 2 * REPLAYS) \
            and now - data.get("follow_mtime", 0) < 900
        up = sum(1 for r, v in live.items() if r in base and v[0] > base[r][0])
        down = sum(1 for r, v in live.items() if r in base and v[0] < base[r][0])
        l_dec = sum(v[0] for v in live.values())
        t = f"the {FULL_SET} not finished on 12-12: {b_end} to the whistle, {b_dec:,} decisions"
        screen.blit(font.render(fit(font, t, w), True, TEXT), (x, y + 62))
        # each engine replays the 791 tapes of the last full run; a tape that does not match is an
        # engine bug to fix
        ftapes = data.get("tapes_full", {"java": (0, 0), "rust": (0, 0)})
        fbad = ftapes["java"][1] + ftapes["rust"][1]
        parts = []
        for eng, name in (("java", "Java"), ("rust", "Rust")):
            ok, bad = ftapes[eng]
            parts.append(f"{name} {ok}/{FULL_SET} match" + (f" ({bad} differ: bugs to fix)" if bad else ""))
        t = "tapes: " + ", ".join(parts)
        screen.blit(font.render(fit(font, t, w), True, RED if fbad else DIM), (x, y + 84))

        # certification
        cy = ry + 162 if show_r61 else ry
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

        # bottom row: two plots over the same time axis, then the commits
        ly = top + ph + 12
        lh = max(60, H - ly - 16)
        bw3 = (W - 80) // 3
        hist = [p for k in ("whistle_full", "decisions_full") for p in data.get(k, [])]
        t0 = min((p[0] for p in hist), default=now - 3600)

        def rate(pts):
            """Least-squares slope (value per second, calendar time) through the points."""
            if len(pts) < 2:
                return 0.0
            mt = sum(t for t, _ in pts) / len(pts)
            mv = sum(v for _, v in pts) / len(pts)
            den = sum((t - mt) ** 2 for t, _ in pts)
            return sum((t - mt) * (v - mv) for t, v in pts) / den if den else 0.0

        # the plots show the full set; the decisions target is 791 x a finished replay's mean
        # decisions in the last full run
        wpts, dpts = data.get("whistle_full", []), data.get("decisions_full", [])
        full = data.get("full", {})
        done = [v[0] for v in full.values() if v[2]]
        d_target = int(FULL_SET * sum(done) / len(done)) if done else 0
        # the axis runs 40 % past now; the projection is drawn to its edge and its label says
        # where it ends (value and time), so the history keeps its room
        t1 = max(now, max((p[0] for p in hist), default=now)) + 0.4 * max(3600, now - t0)

        def dashed(a, b, colour):
            (ax, ay), (bx, by) = a, b
            n = max(1, int(((bx - ax) ** 2 + (by - ay) ** 2) ** 0.5 / 8))
            for i in range(0, n, 2):
                pygame.draw.line(screen, colour, (ax + (bx - ax) * i / n, ay + (by - ay) * i / n),
                                 (ax + (bx - ax) * (i + 1) / n, ay + (by - ay) * (i + 1) / n), 2)

        # the full run in progress (stops25.log), a hollow dot at now: the counts so far
        running_full = data.get("full_running", False)
        live_whistle = sum(1 for v in full.values() if v[2]) if running_full else None
        live_dec = sum(v[0] for v in full.values()) if running_full else None

        def plot(px0, title, pts, ymax, ticks, tick_label, dot_label, target=None, pending=None):
            """One series as a step line (the value holds until the next green re-follow), the
            work periods shaded behind it, a value on each dot (skipped where it would overlap the
            previous one; the last is always shown), recessive grid, day ticks."""
            x, y, w = panel(px0, ly, bw3, lh, title)
            gx, gy, gw, gh = x + 34, y + 6, w - 34 - 8, max(20, ly + lh - y - 32)
            px = lambda t: gx + gw * (t - t0) / (t1 - t0)
            py = lambda v: gy + gh - gh * v / ymax
            for a, b in data.get("work", []):
                a, b = max(a, t0), min(b, t1)
                if b > a:
                    pygame.draw.rect(screen, WORK, (px(a), gy, max(1, px(b) - px(a)), gh))
            for v in ticks:
                pygame.draw.line(screen, BAR, (gx, py(v)), (gx + gw, py(v)), 1)
                lab = small.render(tick_label(v), True, DIM)
                screen.blit(lab, (gx - 6 - lab.get_width(), py(v) - 8))
            day = time.mktime(time.strptime(time.strftime("%Y-%m-%d", time.localtime(t0)), "%Y-%m-%d")) + 86400
            while day < t1:
                lab = small.render(time.strftime("%a %d", time.localtime(day)), True, DIM)
                screen.blit(lab, (px(day) - lab.get_width() / 2, gy + gh + 6))
                pygame.draw.line(screen, BAR, (px(day), gy + gh), (px(day), gy + gh + 4), 1)
                day += 86400
            if not pts:
                return
            line = []
            for i, (t, v) in enumerate(pts):
                if i:
                    line.append((px(t), py(pts[i - 1][1])))
                line.append((px(t), py(v)))
            line.append((px(now), py(pts[-1][1])))
            pygame.draw.lines(screen, GREEN, False, line, 2)
            # projection, dashed and dim: the fitted rate from the last point to the target
            r = rate(pts)
            labels = []
            # a series with no point in the last 24 h is finished work (R6.1 closed 12-13): no
            # projection, which would promise progress nothing is producing (user, 12-15)
            if target and r > 0 and pts[-1][1] < target and now - pts[-1][0] < 86400:
                # from now at the current value: hours since the last green run count against it
                tl, vl = max(now, pts[-1][0]), pts[-1][1]
                t_hit = min(tl + (target - vl) / r, tl + 30 * 86400)
                te = min(t_hit, t1)
                dashed((px(tl), py(vl)), (px(te), py(vl + r * (te - tl))), DIM)
                pygame.draw.line(screen, BAR, (gx, py(target)), (gx + gw, py(target)), 1)
                when = time.strftime("%a %d %H:%M", time.localtime(t_hit))
                lab = small.render(f"-> {dot_label(int(target))} {when}", True, DIM)
                # above the end of the dashed line, inside the plot
                r_lab = pygame.Rect(gx + gw - lab.get_width(), py(vl + r * (te - tl)) - 22, lab.get_width(), lab.get_height())
                r_lab.top = max(r_lab.top, gy)
                screen.blit(lab, r_lab.topleft)
                labels.append(r_lab)
            dots = [pygame.Rect(px(t) - 6, py(v) - 6, 12, 12) for t, v in pts]
            for i in range(len(pts) - 1, -1, -1):  # from the last, so the newest value is placed first
                t, v = pts[i]
                lab = small.render(dot_label(v), True, TEXT)
                lw, lh_ = lab.get_width(), lab.get_height()
                # above, below, upper left, lower right of the dot: the first spot free of other
                # labels and dots
                for ox, oy in ((-lw / 2, -22), (-lw / 2, 8), (-lw - 8, -lh_ / 2), (8, -lh_ / 2),
                               (-lw - 6, -18), (6, 4)):
                    rr = pygame.Rect(px(t) + ox, py(v) + oy, lw, lh_)
                    if not any(rr.inflate(2, 0).colliderect(o) for o in labels + dots):
                        labels.append(rr)
                        screen.blit(lab, rr.topleft)
                        break
            for t, v in pts:
                pygame.draw.circle(screen, PANEL, (px(t), py(v)), 6)
                pygame.draw.circle(screen, GREEN, (px(t), py(v)), 4)
            if pending is not None and running_full:
                # a run in progress counts only the replays followed so far: as text, never as a
                # dot (a partial count drawn on the axis reads as a drop)
                lab = small.render(f"running: {len(full)}/{FULL_SET} done, {dot_label(pending)} so far", True, TEXT)
                screen.blit(lab, (gx + gw - lab.get_width(), gy + 34))
            elif pending is not None and pending != pts[-1][1]:
                # hollow: the last re-follow, not saved green -- still running, or finished with a
                # tape diverged or a replay down (amber then)
                colour = GREEN if running_full else AMBER
                pygame.draw.circle(screen, PANEL, (px(now), py(pending)), 7)
                pygame.draw.circle(screen, colour, (px(now), py(pending)), 5, width=2)
                # under the step line at now: the counts so far of the run in progress
                n_done = len(full)
                lab = small.render(f"{dot_label(pending)} so far ({n_done}/{FULL_SET} followed)" if running_full
                                   else dot_label(pending), True, TEXT if running_full else AMBER)
                yb = max(py(pending), py(pts[-1][1])) + 5
                screen.blit(lab, (min(px(now) + 8, gx + gw - lab.get_width()), yb))

        plot(20, f"History 12-12: replays to whistle, of {FULL_SET}", wpts, FULL_SET,
             (0, 200, 400, 600, 800), str, str, target=FULL_SET, pending=live_whistle)
        top_dec = max([v for _, v in dpts] + [d_target, 1])
        dmax = max(100000, -(-int(top_dec * 1.1) // 100000) * 100000)
        plot(40 + bw3, f"History 12-12: decisions in the {FULL_SET}", dpts, dmax, range(0, dmax + 1, 200000),
             lambda v: f"{v // 1000}k" if v else "0", lambda v: f"{v / 1000:.0f}k", target=d_target or None,
             pending=live_dec)
        # what "not counted" means, under the plots' row when a finished run was not saved
        if not refollowing and live and (tapes_bad or down):
            why = (f"{tapes_bad} tape(s) differ" if tapes_bad else f"{down} replay(s) shorter")
            note = small.render(f"Amber ring: the last run, not counted until it is green ({why}).", True, AMBER)
            screen.blit(note, (20, H - 18))
        # legend for the shading and the projection: under the first plot's title
        lx, lyy = 20 + 14 + 34, ly + 40
        pygame.draw.rect(screen, PANEL, (lx - 4, lyy - 2, 230, 20), border_radius=4)
        pygame.draw.rect(screen, WORK, (lx, lyy + 2, 12, 12), border_radius=2)
        lab = small.render("Claude at work", True, DIM)
        screen.blit(lab, (lx + 18, lyy))
        lx += 18 + lab.get_width() + 14
        dashed((lx, lyy + 8), (lx + 22, lyy + 8), DIM)
        screen.blit(small.render("projection", True, DIM), (lx + 28, lyy))

        x, y, w = panel(60 + 2 * bw3, ly, bw3, lh, "Last commits (cert13)")
        for i, line in enumerate(data.get("commits", [])):
            if y + i * 19 + 16 > ly + lh - 4:
                break
            screen.blit(small.render(fit(small, line, w), True, TEXT if i == 0 else DIM), (x, y + i * 19))

        pygame.display.flip()
        if PNG_OUT:
            # --png <path>: one frame to a file, for checking the layout without a screen
            pygame.image.save(screen, PNG_OUT)
            running = False
        clock.tick(4)
    pygame.quit()


if __name__ == "__main__":
    main()
