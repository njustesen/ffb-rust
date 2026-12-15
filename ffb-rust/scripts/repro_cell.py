"""Reproduce ONE suite cell exactly as the worker ran it -- the only sanctioned way to re-run a red.

    python -I scripts/repro_cell.py --line "<verdict line from a sweep log>" --exe <ffb-parity exe> \
        --out D:/ffb_scratch/<name> [--seeds S-E] [--drive-trace] [--revision u14head|base]

Writes <out>/run.cmd (pinned to cores 0-10, mask 7FF, the user's 70 %; its own FFB_PARITY_ROOT under
<out>) and prints it; run it with `powershell -NoProfile -Command "& cmd.exe /c '<out>\\run.cmd'"`.

Why (2026-12-07): hand-built probe commands started 1,013,727 games (`--seeds N` is a COUNT), and
a stale debug exe ran default batches for `--help`. This script
  * takes the seeds from the verdict line's `seeds=S-E` (or --seeds S-E), always as a range, and
    refuses more than 20 seeds;
  * refuses an exe older than the newest .rs file under crates/ (a stale build);
  * never adds FFB_TRACE (about 1 GB per game); --drive-trace adds FFB_DRIVE_TRACE only.
Verdict line forms understood:
  star / cross:  "<home>_vs_<away> <ed> @<scale> [<hs>|<as>] #w3/621 ... seeds=S-E"
  mirror:        "<race> <ed> @<scale> ... seeds=S-E"
"""
import argparse
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
MAX_SEEDS = 20


def newest_source_mtime():
    newest = 0.0
    for d, _, files in os.walk(os.path.join(REPO, "crates")):
        for f in files:
            if f.endswith(".rs"):
                newest = max(newest, os.path.getmtime(os.path.join(d, f)))
    return newest


def parse_line(line):
    m = re.search(r"seeds=(\d+)-(\d+)", line)
    seeds = (int(m.group(1)), int(m.group(2))) if m else None
    # skill suite (sksweep.py results.txt): "<ed> <squad> parity=a/b reports=c/d rc=N seeds=S-E";
    # the chain runs it at scale 1.0, coverage bias 0, a mirror of the squad.
    sk = re.match(r"\s*(bb\d{4}) (\S+) parity=", line)
    if sk:
        return dict(home=sk.group(2), away=sk.group(2), edition=sk.group(1), scale="1.0",
                    home_star=None, away_star=None, seeds=seeds, coverage_bias="0")
    # view suite (view_suite.py summary.txt): "OK|BAD <ed>_<home>_vs_<away>[__<hs>__<as>] | ... seeds=S-E";
    # the star / cross view chains run at scale 1.0. Stars carry their "star." prefix back.
    vw = re.match(r"\s*(?:OK|BAD)\s+(bb\d{4})_(\S+?)_vs_(\S+?)(?:__(\S+?)__(\S+?))?\s*\|", line)
    if vw:
        star = lambda s: None if s is None else (s if s.startswith("star.") else "star." + s)
        return dict(home=vw.group(2), away=vw.group(3), edition=vw.group(1), scale="1.0",
                    home_star=star(vw.group(4)), away_star=star(vw.group(5)), seeds=seeds, coverage_bias=None)
    head = line.split("#")[0].split("PARITY")[0].strip()
    stars = re.search(r"\[([^|\]]*)\|([^\]]*)\]", head)
    tokens = re.sub(r"\[.*?\]", "", head).split()
    if len(tokens) < 3 or not re.fullmatch(r"bb\d{4}", tokens[1]):
        raise ValueError(f"cannot read the cell from {line!r}")
    cell, edition, scale = tokens[0], tokens[1], tokens[2].lstrip("@")
    if "_vs_" in cell:
        home, away = cell.split("_vs_", 1)
    else:
        home = away = cell
    return dict(home=home, away=away, edition=edition, scale=scale,
                home_star=stars.group(1) if stars else None, away_star=stars.group(2) if stars else None,
                seeds=seeds, coverage_bias=None)


def revision_lines(revision, env):
    """The run.cmd lines that fix the oracle point (U1.8: FFB_SERVER_REVISION=u14head).

    `--revision R` wins; `--revision base` writes an empty value, so a revision the shell that
    runs run.cmd happens to carry cannot leak into a base reproduction. Without the flag the
    caller's FFB_SERVER_REVISION carries over when set. (12-15: a head red reproduced from a
    shell without the variable ran at base; the line was added to run.cmd by hand.)
    """
    if revision is not None:
        value = "" if revision.strip().lower() == "base" else revision.strip()
        return [f"set FFB_SERVER_REVISION={value}"]
    if env.get("FFB_SERVER_REVISION"):
        return [f"set FFB_SERVER_REVISION={env['FFB_SERVER_REVISION']}"]
    return []


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--line", required=True)
    ap.add_argument("--exe", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--seeds", help="S-E, overrides the line's seeds")
    ap.add_argument("--jar", help="the frozen harness jar (default: the newest D:/ffb_star/bin/ffb-ai-cert*.jar)")
    ap.add_argument("--drive-trace", action="store_true")
    ap.add_argument("--state-trace", action="store_true",
                    help="FFB_TRACE=1: every step's full state on both sides, ~0.5-1 GB per game; "
                         "one seed only, delete the output after statediff_step.py")
    ap.add_argument("--revision",
                    help="the oracle point, e.g. u14head; 'base' clears it. Default: the caller's "
                         "FFB_SERVER_REVISION, if set")
    a = ap.parse_args()

    cell = parse_line(a.line)
    seeds = cell["seeds"]
    if a.seeds:
        m = re.fullmatch(r"(\d+)-(\d+)", a.seeds.strip())
        if not m:
            sys.exit("--seeds must be a range S-E (a bare number is a COUNT in the harness)")
        seeds = (int(m.group(1)), int(m.group(2)))
    if not seeds:
        sys.exit("no seeds=S-E on the line; pass --seeds S-E")
    if seeds[1] < seeds[0] or seeds[1] - seeds[0] + 1 > MAX_SEEDS:
        sys.exit(f"refusing seeds {seeds[0]}-{seeds[1]}: at most {MAX_SEEDS} seeds per reproduction")
    if a.state_trace and seeds[0] != seeds[1]:
        sys.exit("--state-trace writes ~1 GB per game: pass --seeds S-S for one seed")
    if not os.path.exists(a.exe):
        sys.exit(f"no exe at {a.exe}")
    # A default pointing at a deleted cert jar ran no Java at all and reported a bogus red
    # (2026-12-09): pick the newest frozen jar that exists, and refuse a missing one.
    if not a.jar:
        jars = [os.path.join("D:/ffb_star/bin", f) for f in os.listdir("D:/ffb_star/bin")
                if re.fullmatch(r"ffb-ai-cert\d+\.jar", f)]
        if not jars:
            sys.exit("no D:/ffb_star/bin/ffb-ai-cert*.jar; pass --jar")
        a.jar = max(jars, key=lambda p: int(re.search(r"cert(\d+)", p).group(1))).replace("\\", "/")
    if not os.path.exists(a.jar):
        sys.exit(f"no jar at {a.jar}")
    if not a.exe.replace("\\", "/").startswith("D:/ffb_star/bin/") and os.path.getmtime(a.exe) < newest_source_mtime():
        sys.exit(f"{a.exe} is older than the newest .rs source: rebuild it first (a frozen D:/ffb_star/bin exe is exempt)")

    os.makedirs(a.out, exist_ok=True)
    args = ["--home", cell["home"], "--away", cell["away"]]
    if cell["home_star"]:
        args += ["--home-star", cell["home_star"]]
    if cell["away_star"]:
        args += ["--away-star", cell["away_star"]]
    args += ["--edition", cell["edition"], "--tier", "3", "--seeds", f"{seeds[0]}-{seeds[1]}", "--no-abort",
             "--agent", "heuristic", "--heur-scale", cell["scale"], "--heur-classes", "all"]
    if cell.get("coverage_bias") is not None:
        args += ["--coverage-bias", cell["coverage_bias"]]
    out = a.out.replace("/", "\\")
    lines = [
        "@echo off",
        f"rem repro_cell.py: {a.line.strip()[:160]}",
        f"cd /d {REPO}",
        f"set FFB_PARITY_ROOT={a.out}/root",
        f"set PARITY_CP={a.jar}",
        "set JAVA_TOOL_OPTIONS=-Xmx1g -XX:+UseSerialGC",
    ]
    if a.drive_trace:
        lines.append("set FFB_DRIVE_TRACE=1")
    if a.state_trace:
        lines.append("set FFB_TRACE=1")
    lines += revision_lines(a.revision, os.environ)
    lines.append(f'start "" /AFFINITY 7FF /B /WAIT {a.exe.replace("/", chr(92))} {" ".join(args)} '
                 f"> {out}\\out.log 2> {out}\\err.log")
    path = os.path.join(a.out, "run.cmd")
    with open(path, "w", newline="\r\n") as f:
        f.write("\n".join(lines) + "\n")
    print(open(path).read())
    print(f"run: powershell -NoProfile -Command \"& cmd.exe /c '{out}\\run.cmd'\"")


if __name__ == "__main__":
    main()
