"""Star cells on MANY seeds (the star suite plays each of its 4,012 cells on one).

    python -I scripts/star_seeds.py --exe D:/ffb_star/bin/ffb-parity-cert15.exe \
        --jobs D:/ffb_scratch/star_seeds/jobs/w1.txt --log D:/ffb_scratch/star_seeds/verdicts.log \
        [--seeds 1-20] [--until 7] [--root D:/ffb_scratch/star_seeds/gate]

Why: dwarf + Grim Ironjaw bb2025 was green on its suite seed and differed on seed 17 of 20
(FINISH_BACKLOG Log 2026-12-03 18:15). A sample of the star schedule on 20 seeds each is a
cheap way to find more of that kind.

--jobs is a job file of scripts/star_jobs.py (`--limit N --workers 1` gives a deterministic
pilot sample): "<edition> <home> <home_star> <away> <away_star>" per line. Each line is one
`scripts/gate.py` run (its own FFB_PARITY_ROOT under --root, fresh JVM, mask 0xF800 = the five
cores a night cert pinned to 0x7FF leaves free). One verdict line per job is appended to
--log; jobs already in the log are skipped, so the run resumes. It stops before starting a
job once the local hour is --until (machine hours: nothing runs 09:00-16:00).
"""
import argparse
import datetime
import subprocess
import sys
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent

ap = argparse.ArgumentParser()
ap.add_argument("--exe", required=True)
ap.add_argument("--jobs", required=True)
ap.add_argument("--log", required=True)
ap.add_argument("--seeds", default="1-20")
ap.add_argument("--root", default="D:/ffb_scratch/star_seeds/gate")
ap.add_argument("--until", type=int, default=7, help="stop when the local hour is this (and before 16)")
ap.add_argument("--mask", default="0xF800", help="affinity mask for gate.py; a second worker takes other cores, its own --root and a disjoint job file")
ap.add_argument("env", nargs="*", help="NAME=VALUE for the harness (PARITY_CP=<frozen jar>), passed to gate.py")
a = ap.parse_args()

log = Path(a.log)
log.parent.mkdir(parents=True, exist_ok=True)
done = set()
if log.exists():
    for line in log.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith(("ok ", "RED ")):
            done.add(line.split("|")[0].split(None, 1)[1].strip())

jobs = [l.split() for l in Path(a.jobs).read_text(encoding="utf-8").splitlines() if l.strip()]
for ed, home, home_star, away, away_star in jobs:
    key = f"{ed} {home} {home_star} {away} {away_star}"
    if key in done:
        continue
    hour = datetime.datetime.now().hour
    if a.until <= hour < 16:
        print(f"stopping: it is {hour}:00, --until {a.until}", flush=True)
        break
    cell = f"{ed}:{home}:{away}"
    out = subprocess.run(
        [sys.executable, "-I", str(SCRIPTS / "gate.py"), "--exe", a.exe, "--root", a.root, "--seeds", a.seeds,
         "--mask", a.mask, "--extra", f"--home-star {home_star} --away-star {away_star}"] + a.env + [cell],
        capture_output=True, text=True, errors="replace").stdout
    verdict = next((l for l in out.splitlines() if l.startswith(("ok ", "RED "))), "RED  no verdict line")
    detail = [l.strip() for l in out.splitlines() if "FAIL" in l or "DIFF" in l][:3]
    status = "ok " if verdict.startswith("ok") else "RED "
    with log.open("a", encoding="utf-8") as fh:
        fh.write(f"{status}{key} | {verdict[3:].strip()}" + ("".join(" || " + d for d in detail)) + "\n")
    print(f"{status}{key}", flush=True)
print("star_seeds done", flush=True)
