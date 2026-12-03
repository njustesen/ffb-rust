"""Gate COMMITTED code while the main tree keeps changing (FINISH_BACKLOG: the loop must not wait).

    python -I scripts/gate_worktree.py [--seeds 1-20] bb2020:ogre bb2025:human ...

Run it in the background and keep working. It
1. checks out the main tree's HEAD (detached) in the scratch worktree `../../ffb-gate-wt`
   (create once: `git worktree add -f --detach ../ffb-gate-wt HEAD` from the repo root),
2. builds `ffb-parity` there in release mode into `../../target-gate` (its own target dir, so
   neither the main `target/` nor `../target-fix` is touched and no edit made after the commit
   can reach the exe),
3. runs `scripts/gate.py` with that exe from the MAIN tree (the jar, `ffb-java/ffb/ffb-server`
   and `data/` are read there; none of them is rebuilt).

All arguments are passed on to gate.py. Prints the commit it gated first.
"""
import os
import subprocess
import sys
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
REPO = SCRIPTS.parent.parent              # repo root
WT = (REPO.parent / "ffb-gate-wt").resolve()
TARGET = (REPO.parent / "target-gate").resolve()

if not WT.exists():
    sys.exit(f"no worktree at {WT}: git worktree add -f --detach ../ffb-gate-wt HEAD")
# `--commit <rev>` gates that commit instead of HEAD (bisecting a red).
rev = "HEAD"
if "--commit" in sys.argv:
    at = sys.argv.index("--commit")
    rev = sys.argv[at + 1]
    del sys.argv[at:at + 2]
head = subprocess.check_output(["git", "-C", str(REPO), "rev-parse", rev], text=True).strip()
subprocess.check_call(["git", "-C", str(WT), "checkout", "-q", "--detach", head])
print(f"gating commit {head[:9]} ({subprocess.check_output(['git', '-C', str(REPO), 'log', '-1', '--format=%s', head], text=True).strip()[:90]})", flush=True)

env = dict(os.environ, CARGO_TARGET_DIR=str(TARGET))
log = TARGET / "build.log"
TARGET.mkdir(parents=True, exist_ok=True)
with log.open("w", encoding="utf-8", errors="replace") as fh:
    rc = subprocess.call(["cargo", "build", "--release", "-p", "ffb-parity", "-j", "4"],
                         cwd=WT / "ffb-rust", env=env, stdout=fh, stderr=subprocess.STDOUT)
if rc != 0:
    errs = [l for l in log.read_text(encoding="utf-8", errors="replace").splitlines() if l.startswith("error")]
    print("\n".join(errs[:20]))
    sys.exit(f"build failed, see {log}")
exe = TARGET / "release" / "ffb-parity.exe"
sys.exit(subprocess.call([sys.executable, "-I", str(SCRIPTS / "gate.py"), "--exe", str(exe)] + sys.argv[1:]))
