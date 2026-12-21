"""Run a few parity gates and print one verdict line each (FINISH_BACKLOG day-sized gates).

    python -I scripts/gate.py --exe ../../target-fix/release/ffb-parity.exe --seeds 1-20 \
        bb2020:ogre bb2020:amazon@1.0 bb2025:human:orc bb2016:dwarf@0

A gate is `<edition>:<home>[:<away>][@<scale>]` (away defaults to home = a mirror cell; scale
defaults to 1.0). Extra `NAME=VALUE` arguments are set in the harness's environment
(`FFB_INDUCEMENT_CASH=600000`), and `--extra "<args>"` is appended to the harness command line
(`--extra "--coverage-bias 1"`).

Each gate gets its own FFB_PARITY_ROOT under --root, a fresh JVM (no --reuse-java), the cert
suites' agent flags (`--agent heuristic --heur-classes all --tier 3`), and runs pinned to --mask
(default 0xF800: the five cores a night cert pinned to 0x7FF leaves free). Output per gate:
the PARITY and REPORTS lines, and for a red gate the first failing lines. Exit code 1 if any gate
is not `N/N games match` with identical reports.
"""
import argparse
import os
import re
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent  # ffb-rust/ (the harness's working directory)

ap = argparse.ArgumentParser()
ap.add_argument("--exe", default="target/release/ffb-parity.exe")
# User, 2026-12-05: "One unique seed per run". Without --seeds every gate draws --n seeds no
# earlier run played (scripts/seed_alloc.py); --seeds a-b reproduces a run.
ap.add_argument("--seeds", default=None)
ap.add_argument("--n", type=int, default=5)
ap.add_argument("--root", default="D:/ffb_scratch/gate")
ap.add_argument("--mask", default="0xF800")
ap.add_argument("--extra", default="")
ap.add_argument("gates", nargs="+")
a = ap.parse_args()

env = dict(os.environ)
gates = []
for g in a.gates:
    if re.match(r"^[A-Z_][A-Z0-9_]*=", g):
        k, v = g.split("=", 1)
        env[k] = v
    else:
        gates.append(g)
exe = (REPO / a.exe).resolve()
if not exe.exists():
    sys.exit(f"no harness at {exe}")
age_min = (time.time() - exe.stat().st_mtime) / 60
print(f"exe {exe} (built {age_min:.0f} min ago), seeds {a.seeds or f'{a.n} fresh per gate'}")
sys.path.insert(0, str(REPO / "scripts"))
from seed_alloc import allocate
mask = int(a.mask, 0)
bad = 0
for g in gates:
    m = re.match(r"^(bb20\d\d):([\w.]+?)(?::([\w.]+))?(?:@([\w.]+))?$", g)
    if not m:
        sys.exit(f"bad gate {g!r}")
    ed, home, away, scale = m.group(1), m.group(2), m.group(3) or m.group(2), m.group(4) or "1.0"
    tag = f"{home}_vs_{away}_{ed}_{scale}"
    root = Path(a.root) / tag
    root.mkdir(parents=True, exist_ok=True)
    env["FFB_PARITY_ROOT"] = root.as_posix()
    seeds = a.seeds or allocate(a.n)
    cmd = [str(exe), "--home", home, "--away", away, "--edition", ed, "--tier", "3", "--seeds", seeds,
           "--no-abort", "--agent", "heuristic", "--heur-scale", scale, "--heur-classes", "all"] + a.extra.split()
    # User, 2026-12-21: FFB_JAVA_CACHE=<dir> (or a NAME=VALUE argument) runs the gate through
    # scripts/java_cache.py: Java's output from the cache when jar, data, revision, cell and seeds match.
    # Only with fixed --seeds: fresh seeds never repeat, so their entries would never be hit.
    jc = env.get("FFB_JAVA_CACHE", "")
    if a.seeds and jc and jc.lower() not in ("off", "none", "0"):
        cmd = [sys.executable, "-I", str(REPO / "scripts" / "java_cache.py"), "run", "--cache", jc,
               "--mask", hex(mask), "--"] + cmd
    out = root / "gate.log"
    t0 = time.time()
    with out.open("w", encoding="utf-8", errors="replace") as fh:
        p = subprocess.Popen(cmd, cwd=REPO, env=env, stdout=fh, stderr=subprocess.STDOUT)
        try:
            import ctypes
            h = ctypes.windll.kernel32.OpenProcess(0x0200 | 0x0400, False, p.pid)
            ctypes.windll.kernel32.SetProcessAffinityMask(h, mask)
            ctypes.windll.kernel32.CloseHandle(h)
        except Exception:
            pass
        rc = p.wait()
    lines = out.read_text(encoding="utf-8", errors="replace").splitlines()
    parity = [l for l in lines if l.startswith("PARITY: ")]
    reports = [l for l in lines if l.startswith("REPORTS: ")]
    v = next((l for l in reversed(parity) if "games match" in l), parity[-1] if parity else f"NO VERDICT exit={rc}")
    r = reports[-1] if reports else "no REPORTS line"
    # FINISH_BACKLOG R2.2: GameEvent kinds paired with a Java report id; counted like REPORTS.
    events = [l for l in lines if l.startswith("EVENTS: ")]
    e = events[-1] if events else "no EVENTS line"
    # FINISH_BACKLOG R2.3: the step-stack digest at each decision; counted like REPORTS.
    stacks = [l for l in lines if l.startswith("STACK: ")]
    s = stacks[-1] if stacks else "no STACK line"
    mm = re.search(r"PARITY: (\d+)/(\d+) games match", v)
    rr = re.search(r"REPORTS: (\d+)/(\d+)", r)
    ee = re.search(r"EVENTS: (\d+)/(\d+)", e)
    ss = re.search(r"STACK: (\d+)/(\d+)", s)
    # FINISH_BACKLOG R1.2: a dialog ParityRunner left to the unseeded RandomStrategy is red.
    unhandled = sum(1 for l in lines if "UNHANDLED_DIALOG" in l)
    # U0.1: a gate cannot pass on absent data. A missing REPORTS / EVENTS / STACK line is red, and
    # so is a skipped game (a log on one side only, or a log without stack digests).
    green = bool(mm and mm.group(1) == mm.group(2) and int(mm.group(2)) > 0
                 and all(x and x.group(1) == x.group(2) == mm.group(2) for x in (rr, ee, ss))
                 and all(re.search(r", 0 skipped\.", t) for t in (r, e, s))
                 and "JAVA-CRASH" not in v and unhandled == 0)
    uh = f"  unhandled={unhandled}" if unhandled else ""
    jcl = next((l for l in lines if l.startswith("JAVA-CACHE ")), None)
    jcs = f"  java={jcl.split()[1]}" if jcl else ""
    print(f"{'ok ' if green else 'RED'} {g:<34} {(time.time() - t0) / 60:4.1f}m  {v}  {r}  {e}  {s}{uh}  seeds={seeds}{jcs}", flush=True)
    if not green:
        bad += 1
        for l in [l for l in lines if re.search(r"PARITY FAIL|ACTIONS DIFF|EVENTS DIFF|STACK DIFF|panicked|JAVA-CRASH|stalled|UNHANDLED", l)][:6]:
            print("      " + l[:220])
        print(f"      log: {out}")
sys.exit(1 if bad else 0)
